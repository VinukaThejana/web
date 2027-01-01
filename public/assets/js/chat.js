// Saved, end-to-end encrypted chat on MLS (needs e2e.js). Three pages use it:
//
// - /admin/chat ([data-new-room], [data-open-room]): makes a room id (16
//   random bytes) and opens /admin/chat/{room}, or opens a pasted room link.
//   A link carries no key.
// - /admin/chat/{room} and the guest page /chat/{room}/join/{token}
//   ([data-chat], templates/chat/client.html): the room itself. Guests first
//   give a name ([data-chat-join]).
//
// The encryption is chat-core (Rust, OpenMLS), built to wasm in chat-core/ by
// chat-core/build-web.sh. It does no I/O: this file opens the socket, passes it
// frames, sends what it returns and keeps what it saves. Each device (one per
// browser, room and name) has its own keys, and a member has to approve it
// after comparing its safety code. The relay is the Cloudflare Worker: it
// orders messages and keeps only ciphertext, for 30 days. Its frames are
// listed in the Worker's chat.js.
//
// What a device saves is encrypted with an AES-GCM key that WebCrypto won't
// export, in one IndexedDB transaction, before anything it covers is sent. A Web
// Lock keeps a room to one tab, so two can't use the same keys at once.
// Signing out closes live member rooms. Forgetting removes the saved device.
//
// A message decrypts to JSON
// {"kind":"text"|"code"|"file"|"secret", text?, lang?, name?, mime?, size?, data?, url?}.
//
// The composer is one box, and the sender never picks a kind: what is typed
// or pasted goes as "code" when it looks like code (or is fenced in ```) and
// as "text" otherwise; files dropped on the room, pasted, or attached go as
// "file"; members' text goes as a "secret" link when its toggle is on, which
// turns itself on for things that look like keys or passwords.
(() => {
	const PING_MS = 25_000;
	const MAX_FRAME = 4 * 1024 * 1024;
	// A file is base64 inside the encrypted JSON, which is base64 again in the
	// frame (about 1.78x), so 2 MiB is the most that fits the 4 MiB frame limit.
	const MAX_FILE = 2 * 1024 * 1024;
	const IMAGE_TYPES = new Set(["image/png", "image/jpeg", "image/gif", "image/webp", "image/avif"]);
	// Secrets sent from chat: one open, 24 hours.
	const SECRET_TTL = 86_400;
	const DB_NAME = "vinuka-chat";
	// This script's `?v=`, so the wasm is fetched (and cached) with it.
	const VERSION = new URL(document.currentScript.src).search;

	setUpLobby();

	const root = document.querySelector("[data-chat]");
	if (!root) return;

	const roomId = root.dataset.room;
	const ticketUrl = root.dataset.ticketUrl;
	const guestsUrl = root.dataset.guestsUrl;
	const btnClass = root.dataset.kitBtn;
	const isMember = Boolean(guestsUrl);

	const stateLine = root.querySelector("[data-chat-state]");
	const scroller = root.querySelector("[data-chat-scroll]");
	const log = root.querySelector("[data-chat-log]");
	const empty = root.querySelector("[data-chat-empty]");
	const roster = root.querySelector("[data-chat-roster]");
	const count = root.querySelector("[data-chat-count]");
	const form = root.querySelector("[data-chat-compose]");
	const sendButton = root.querySelector("[data-chat-send]");
	const composeStatus = root.querySelector("[data-chat-compose-status]");
	const detected = root.querySelector("[data-chat-detected]");
	const attachedList = root.querySelector("[data-chat-attached]");
	const fileInput = root.querySelector("[data-chat-file]");
	// Only members have the toggle: guests can't create secrets.
	const secretToggle = root.querySelector("[data-chat-secret]");

	const gate = root.querySelector("[data-chat-gate]");
	const gateText = root.querySelector("[data-chat-gate-text]");
	const gateCode = root.querySelector("[data-chat-gate-code]");
	const gateAgain = root.querySelector("[data-chat-gate-again]");
	const requestSection = root.querySelector("[data-chat-requests-section]");
	const requestList = root.querySelector("[data-chat-requests]");
	const deviceSection = root.querySelector("[data-chat-devices-section]");
	const deviceList = root.querySelector("[data-chat-devices]");
	const roomCode = root.querySelector("[data-chat-room-code]");
	const forgetButton = root.querySelector("[data-chat-forget]");

	let socket = null;
	let pingTimer = 0;
	let resendTimer = 0;
	let attempt = 0;
	let failedOpens = 0;
	let stopped = false;
	let guestName = "";
	let previous = null;
	// The MLS room, its saved form, and the last view it gave.
	let chat = null;
	let store = null;
	let identity = null;
	let account = null;
	let view = null;
	// The core is used by one step at a time: run it, save, then send.
	let work = Promise.resolve();

	setUpCompose();
	setUpDeviceActions();
	if (isMember) {
		setUpMemberActions();
		if (!window.BroadcastChannel) return stop("This browser cannot receive sign-out notifications.");
		const logout = new BroadcastChannel("vinuka-logout");
		logout.onmessage = () => {
			stop("Signed out.");
			root.replaceChildren();
			// The submitting tab must still complete its normal form navigation.
			if (!leaving) location.replace("/admin/login");
		};
		let leaving = false;
		document.querySelector("form[action='/admin/logout']")?.addEventListener("submit", () => {
			leaving = true;
		});
		window.addEventListener("pageshow", (event) => {
			if (event.persisted) location.reload();
		});
	}

	const join = document.querySelector("[data-chat-join]");
	if (join) {
		setUpGuestJoin(join);
	} else {
		start();
	}

	async function start() {
		if (!navigator.locks || !window.indexedDB || !window.WebAssembly) {
			return stop("This browser is too old for saved, encrypted chat.");
		}
		await ownTheRoom();
		connect();
	}

	// One tab per room: two using the same saved keys would break the encryption.
	function ownTheRoom() {
		const name = `${DB_NAME}:${roomId}`;
		return new Promise((resolve) => {
			// Held until the tab closes.
			const hold = () => {
				resolve();
				return new Promise(() => {});
			};
			navigator.locks.request(name, { ifAvailable: true }, (lock) => {
				if (lock) return hold();
				setState("wait", "Open in another tab. This one takes over when that one closes.");
				navigator.locks.request(name, hold);
			});
		});
	}

	// ---- What this device keeps ----------------------------------------------

	const result = (request) =>
		new Promise((resolve, reject) => {
			request.onsuccess = () => resolve(request.result);
			request.onerror = () => reject(request.error);
		});

	// The room snapshot and append-only messages share a transaction. Array
	// keys group the messages separately from the string-keyed snapshot.
	async function openStore(record) {
		const opening = indexedDB.open(DB_NAME, 1);
		opening.onupgradeneeded = () => {
			opening.result.createObjectStore("keys");
			opening.result.createObjectStore("rooms");
		};
		const db = await result(opening);
		// Allow another tab to upgrade or clear the database.
		db.onversionchange = () => {
			db.close();
			stop("This browser's saved chat was deleted. Reload the page to start again.");
		};

		const read = (name, key) => result(db.transaction(name).objectStore(name).get(key));
		const write = (name, change) =>
			new Promise((resolve, reject) => {
				const transaction = db.transaction(name, "readwrite", { durability: "strict" });
				try {
					change(transaction.objectStore(name));
				} catch (error) {
					transaction.abort();
					throw error;
				}
				transaction.oncomplete = () => resolve();
				transaction.onabort = () => reject(transaction.error);
			});

		let key = await read("keys", "wrap");
		if (!key) {
			const fresh = await crypto.subtle.generateKey({ name: "AES-GCM", length: 256 }, false, ["encrypt", "decrypt"]);
			// `add` fails if another tab got there first: theirs is used then.
			await write("keys", (keys) => keys.add(fresh, "wrap")).catch(() => {});
			key = await read("keys", "wrap");
		}

		const range = IDBKeyRange.bound([record], [record, []]);
		const encoder = new TextEncoder();
		const decoder = new TextDecoder();
		let index = [];
		let sealedIdentity;
		const age = 30 * 24 * 60 * 60 * 1000;

		// Keep only metadata in memory. The transcript is already rendered.
		async function save(identity, state, added = []) {
			sealedIdentity ??= await E2E.seal(key, identity);
			const snapshot = { identity: sealedIdentity, state: await E2E.seal(key, state) };
			const rows = [];
			for (const item of added) {
				const bytes = encoder.encode(JSON.stringify(item));
				rows.push({ seq: item.seq, sealed: await E2E.seal(key, bytes) });
				index.push({ seq: item.seq, at: item.at, size: bytes.length });
			}
			const cutoff = Date.now() - age;
			let bytes = 0;
			const keep = new Set();
			for (let i = index.length - 1; i >= 0; i--) {
				const item = index[i];
				if (item.at < cutoff) continue;
				bytes += item.size;
				if (keep.size >= 1000 || bytes > 30 * 1024 * 1024) break;
				keep.add(item.seq);
			}
			const removed = index.filter((item) => !keep.has(item.seq));
			await write("rooms", (rooms) => {
				rooms.put(snapshot, record);
				for (const row of rows) rooms.put(row.sealed, [record, row.seq]);
				for (const item of removed) rooms.delete([record, item.seq]);
			});
			index = index.filter((item) => keep.has(item.seq));
			return { keep, removed };
		}

		return {
			async load() {
				const saved = await read("rooms", record);
				if (!saved) return null;
				sealedIdentity = saved.identity;
				const rows = await result(db.transaction("rooms").objectStore("rooms").getAll(range));
				const history = [];
				for (const row of rows) {
					const bytes = await E2E.open(key, row);
					const item = JSON.parse(decoder.decode(bytes));
					index.push({ seq: item.seq, at: item.at, size: bytes.length });
					history.push(item);
				}
				return {
					identity: await E2E.open(key, saved.identity),
					state: saved.state ? await E2E.open(key, saved.state) : undefined,
					history,
				};
			},
			save,
			expired: () => index.some((item) => item.at < Date.now() - age),
			forget: () => write("rooms", (rooms) => {
				rooms.delete(record);
				rooms.delete(range);
			}),
		};
	}

	function updateLog({ keep, removed }, added) {
		for (const item of removed) {
			const node = log.querySelector(`[data-seq="${item.seq}"]`);
			const link = node?.querySelector("a[download]");
			if (link) URL.revokeObjectURL(link.href);
			node?.remove();
		}
		for (const item of added) if (keep.has(item.seq)) showMessage(item);
		empty.hidden = Boolean(log.childElementCount);
	}

	// Loads the core and this device's room, for the name on the ticket (a
	// member approves a device only when both say the same).
	async function openRoom({ ticket, account: owner }) {
		const [payload] = ticket.split(".");
		const { name, kind } = JSON.parse(new TextDecoder().decode(E2E.b64url.decode(payload)));
		const core = await import(`/assets/js/chat-core/chat_core.js${VERSION}`);
		await core.default({ module_or_path: `/assets/js/chat-core/chat_core_bg.wasm${VERSION}` });
		if (isMember && !owner) throw new Error("Missing account.");
		account = owner;
		store = await openStore(JSON.stringify([roomId, kind, owner ?? name]));
		const saved = await store.load();
		identity = saved?.identity ?? core.newIdentity(name, kind === "guest");
		chat = new core.Chat(identity, roomId, saved?.state);
		// Migrate any messages still in an older snapshot, then prune before display.
		const embedded = JSON.parse(chat.history());
		const changes = await store.save(identity, chat.save(), embedded);
		updateLog(changes, [...(saved?.history ?? []), ...embedded]);
		setInterval(() => {
			if (!stopped && store.expired()) step(() => "{}").catch(report);
		}, 60_000);
		showView(JSON.parse(chat.view()));
	}

	// Runs one step of the core. What it changed is saved before any frame it
	// asked for leaves, so the relay never gets ahead of what is kept here.
	function step(call) {
		const done = work.then(async () => {
			if (stopped) throw new Error("Chat has stopped.");
			let output = null;
			let failure = null;
			try {
				output = JSON.parse(call(chat));
			} catch (error) {
				failure = error;
			}
			let changes;
			const added = output?.added ?? [];
			try {
				changes = await store.save(identity, chat.save(), added);
			} catch {
				stop("This browser couldn't save the room's keys, so the chat stopped. Check its storage, then reload.");
				throw new Error("Could not save the room. Your draft is still here.");
			}
			for (const frame of output?.send ?? []) {
				if (socket?.readyState === WebSocket.OPEN) socket.send(frame);
			}
			updateLog(changes, added);
			showView(JSON.parse(chat.view()));
			if (failure) throw failure;
		});
		work = done.catch(() => {});
		return done;
	}

	const report = (error) => {
		composeStatus.textContent = error?.message || "Something went wrong with that.";
	};

	// ---- Connection -----------------------------------------------------------

	function setState(tone, text) {
		stateLine.dataset.tone = tone;
		stateLine.textContent = text;
	}

	// A ticket request that should not be retried.
	class Fatal extends Error {}

	async function ticket() {
		const response = await fetch(ticketUrl, {
			method: "POST",
			headers: { "content-type": "application/json" },
			body: JSON.stringify(isMember ? {} : { name: guestName }),
		});
		if (response.ok) return response.json();
		const message = await E2E.errorMessage(response, "");
		if (response.status === 503) throw new Fatal("Chat is turned off on this site right now.");
		if (response.status === 404) throw new Fatal("This guest link has expired or was revoked.");
		if (response.status === 401) throw new Fatal("You were signed out. Sign in again to rejoin.");
		if (response.status === 400) throw new Fatal(message || "That name can't be used.");
		throw new Error(message || `Ticket request failed (${response.status}).`);
	}

	async function connect() {
		if (stopped) return;
		setState("wait", attempt ? "Reconnecting…" : "Connecting…");
		let issued;
		try {
			issued = await ticket();
		} catch (error) {
			if (error instanceof Fatal) return stop(error.message);
			return retry();
		}
		if (stopped) return;
		if (chat && issued.account !== account) return location.reload();
		if (!chat) {
			try {
				await openRoom(issued);
			} catch {
				return stop("The room couldn't be opened on this device. Reload to try again.");
			}
		}
		if (stopped) return;
		const scheme = location.protocol === "https:" ? "wss" : "ws";
		const ws = new WebSocket(`${scheme}://${location.host}${issued.ws}?t=${encodeURIComponent(issued.ticket)}`);
		let opened = false;
		ws.addEventListener("open", () => {
			opened = true;
			attempt = 0;
			failedOpens = 0;
			socket = ws;
			step((room) => room.connected()).catch(report);
			pingTimer = setInterval(() => ws.send('{"t":"ping"}'), PING_MS);
		});
		ws.addEventListener("message", (event) => receive(event.data));
		ws.addEventListener("close", () => {
			clearInterval(pingTimer);
			clearTimeout(resendTimer);
			resendTimer = 0;
			if (socket === ws) socket = null;
			sendButton.disabled = true;
			if (!opened) failedOpens++;
			if (!stopped) retry();
		});
	}

	function retry() {
		attempt++;
		const delay = Math.min(30_000, 1000 * 2 ** (attempt - 1)) * (0.8 + Math.random() * 0.4);
		const seconds = Math.ceil(delay / 1000);
		// The Worker refuses a full room (50 people) before the upgrade, which a
		// browser only sees as a failed connection.
		setState(
			"bad",
			failedOpens >= 3
				? `Can't reach the room: it may be full or chat may be down. Trying again in ${seconds} s.`
				: `Disconnected. Trying again in ${seconds} s.`,
		);
		setTimeout(connect, delay);
	}

	function stop(message) {
		stopped = true;
		socket?.close();
		setState("bad", message);
		sendButton.disabled = true;
	}

	function receive(data) {
		let frame;
		try {
			frame = JSON.parse(data);
		} catch {
			return;
		}
		if (frame.t === "presence") showPresence(frame.members ?? []);
		else if (frame.t === "error") showRelayError(frame.code);
		else if (frame.t !== "pong") step((room) => room.handle(data, Date.now())).catch(report);
	}

	function showRelayError(code) {
		composeStatus.textContent =
			{
				too_large: "That was too large for the relay.",
				rate_limited: view?.status === "waiting"
					? "The join queue is full. Retrying shortly…"
					: "Slow down: up to 20 messages every 10 seconds.",
				bad_frame: "The relay refused that message.",
			}[code] ?? "The relay refused that message.";
		// What didn't get through is still queued: a new connection sends it.
		if (code === "rate_limited" && (view?.sending || view?.status === "waiting") && !resendTimer) {
			resendTimer = setTimeout(() => socket?.close(), 11_000);
		}
	}

	// ---- This device and the others -------------------------------------------

	function showView(next) {
		view = next;
		const ready = view.status === "ready";
		forgetButton.disabled = view.status === "connecting";
		sendButton.disabled = stopped || !(ready && socket);
		if (socket && !stopped) {
			const [tone, text] = {
				ready: ["ok", "Connected"],
				waiting: ["wait", "Waiting for approval"],
				denied: ["bad", "Turned down"],
				removed: ["bad", "Removed from the room"],
				connecting: ["wait", "Catching up…"],
			}[view.status];
			setState(tone, text);
		}

		const gates = {
			waiting:
				"A signed-in member has to let this device in. Ask them to check that they see these digits, then approve.",
			denied: "A member turned this device down.",
			removed: "A member removed this device. What you already read is still below.",
		};
		gate.hidden = !gates[view.status];
		gateText.textContent = gates[view.status] ?? "";
		gateCode.textContent = view.status === "waiting" ? view.my_code : "";
		gateAgain.hidden = view.status !== "denied" && view.status !== "removed";

		showRequests(view.requests);
		showDevices(view.devices);
		roomCode.textContent = view.room_code ?? "";
		if (view.sending && ready) composeStatus.textContent = `Sending ${view.sending}…`;
		else if (composeStatus.textContent.startsWith("Sending ")) composeStatus.textContent = "";
	}

	// Rebuilt only when something changed, so a button isn't replaced mid-click.
	function fill(list, items, render) {
		const next = JSON.stringify(items);
		if (list.dataset.shown === next) return;
		list.dataset.shown = next;
		list.replaceChildren(...items.map(render));
	}

	function actionButton(text, action, value) {
		return el("button", { type: "button", class: btnClass, "data-act": action, "data-value": value }, text);
	}

	function deviceItem(device, tag, ...buttons) {
		return el(
			"li",
			{ class: "chat-device" },
			el(
				"p",
				{ class: "chat-device-name" },
				el("b", null, device.name),
				device.role === "guest" ? el("span", { class: "chat-tag" }, "Guest") : null,
				tag ? el("span", { class: "chat-tag" }, tag) : null,
			),
			el("p", { class: "chat-digits" }, device.device),
			buttons.length ? el("div", { class: "chat-device-acts" }, ...buttons) : null,
		);
	}

	function showRequests(requests) {
		requestSection.hidden = requests.length === 0;
		fill(requestList, requests, (request) =>
			deviceItem(request, null, actionButton("Approve", "approve", request.rid), actionButton("Deny", "deny", request.rid)),
		);
		for (const button of requestList.querySelectorAll("[data-act='approve']")) button.disabled = view.busy;
	}

	function showDevices(devices) {
		deviceSection.hidden = devices.length === 0;
		fill(deviceList, devices, (device) =>
			deviceItem(
				device,
				device.me ? "This device" : null,
				...(isMember && !device.me ? [actionButton("Remove", "remove", device.device)] : []),
			),
		);
	}

	async function forget() {
		stop("Forgetting this room…");
		await work;
		await store?.forget();
		location.reload();
	}

	function setUpDeviceActions() {
		root.addEventListener("click", (event) => {
			const button = event.target.closest("[data-act]");
			if (!button) return;
			const { act, value } = button.dataset;
			if (act === "remove") {
				const device = view.devices.find((d) => d.device === value);
				if (!device || !confirm(`Remove ${device.name}'s device? It can't read anything sent from now on.`)) return;
			}
			composeStatus.textContent = "";
			step((room) => room[act](value)).catch(report);
		});
		forgetButton.addEventListener("click", () => {
			if (!view || view.status === "connecting") return;
			if (isMember && view.status === "ready" && !view.devices.some((device) => !device.me && device.role === "member")) {
				alert("Approve another member device before forgetting this one. Otherwise nobody can approve your return.");
				return;
			}
			if (confirm("Forget this room on this device? Its saved messages here are deleted.")) forget();
		});
		gateAgain.addEventListener("click", () => {
			if (confirm("Asking as a new device deletes this device’s saved messages. Continue?")) forget();
		});
	}

	// ---- Presence -------------------------------------------------------------

	// One entry per socket, so the same person in two tabs is listed once.
	function showPresence(members) {
		const people = new Map();
		for (const { name, kind } of members) {
			const id = `${kind}:${name}`;
			people.set(id, { name, kind });
		}
		roster.replaceChildren(
			...[...people.values()].map(({ name, kind }) =>
				el(
					"li",
					{ class: "chat-person", "data-kind": kind },
					el("span", { class: "chat-rn", "aria-hidden": "true" }, initials(name)),
					el("span", { class: "chat-person-name" }, name),
					kind === "guest" ? el("span", { class: "chat-tag" }, "Guest") : null,
				),
			),
		);
		count.textContent = String(people.size);
		if (previous) {
			for (const [id, person] of people) if (!previous.has(id)) systemLine(`${person.name} joined`);
			for (const [id, person] of previous) if (!people.has(id)) systemLine(`${person.name} left`);
		}
		previous = people;
	}

	function initials(name) {
		const letters = name
			.split(/\s+/)
			.filter(Boolean)
			.slice(0, 2)
			.map((word) => [...word][0].toUpperCase())
			.join("");
		return letters || "?";
	}

	// ---- Messages -------------------------------------------------------------

	function el(tag, attributes, ...children) {
		const node = document.createElement(tag);
		for (const [name, value] of Object.entries(attributes ?? {})) {
			if (value !== null && value !== undefined) node.setAttribute(name, value);
		}
		node.append(...children.filter((child) => child !== null && child !== undefined));
		return node;
	}

	// Follows new messages while the reader is at the bottom of the log
	// (images grow it once they load); scrolling up stops following.
	let following = true;
	scroller.addEventListener("scroll", () => {
		following = scroller.scrollHeight - scroller.scrollTop - scroller.clientHeight < 80;
	});
	const follow = () => {
		if (following) scroller.scrollTop = scroller.scrollHeight;
	};

	function append(item) {
		empty.hidden = true;
		log.append(item);
		for (const img of item.querySelectorAll("img")) img.addEventListener("load", follow, { once: true });
		follow();
	}

	function systemLine(text) {
		append(el("li", { class: "chat-sys" }, text));
	}

	const clock = { hour: "2-digit", minute: "2-digit" };

	function when(at) {
		return at.toDateString() === new Date().toDateString()
			? at.toLocaleTimeString(undefined, clock)
			: at.toLocaleString(undefined, { month: "short", day: "numeric", ...clock });
	}

	// An item from the core: {from, role, at, payload, mine}.
	function showMessage(item) {
		const at = new Date(item.at);
		const from = String(item.from);
		append(
			el(
				"li",
				{ class: "chat-msg", "data-seq": item.seq, "data-kind": item.role, "data-mine": item.mine ? "" : null },
				el("span", { class: "chat-rn", "aria-hidden": "true" }, initials(from)),
				el(
					"div",
					{ class: "chat-msg-main" },
					el(
						"p",
						{ class: "chat-msg-hd" },
						el("b", null, from),
						item.role === "guest" ? el("span", { class: "chat-tag" }, "Guest") : null,
						item.mine ? el("span", { class: "chat-tag" }, "You") : null,
						el("time", { datetime: at.toISOString() }, when(at)),
					),
					item.payload ? body(item.payload) : el("p", { class: "chat-bad" }, "Couldn't decrypt this message."),
				),
			),
		);
	}

	function body(payload) {
		switch (payload.kind) {
			case "text":
				return el("p", { class: "chat-text" }, String(payload.text ?? ""));
			case "code":
				return codeBlock(String(payload.text ?? ""), String(payload.lang ?? ""));
			case "file":
				return fileBody(payload);
			case "secret":
				return secretBody(String(payload.url ?? ""));
			default:
				return el("p", { class: "chat-bad" }, "A message this page can't show.");
		}
	}

	function copyButton(text, label = "Copy") {
		return el("button", { type: "button", class: btnClass, "data-action": "copy", "data-copy-text": text, "data-copied": "Copied" }, label);
	}

	function codeBlock(text, lang) {
		return el(
			"div",
			{ class: "chat-code" },
			el("div", { class: "chat-code-hd" }, el("span", null, lang || "Code"), copyButton(text)),
			el("pre", { tabindex: "0" }, el("code", null, text)),
		);
	}

	function size(bytes) {
		if (bytes < 1024) return `${bytes} B`;
		if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(0)} KB`;
		return `${(bytes / 1024 / 1024).toFixed(1)} MB`;
	}

	function fileBody(payload) {
		let bytes;
		try {
			bytes = E2E.b64.decode(String(payload.data ?? ""));
		} catch {
			return el("p", { class: "chat-bad" }, "A file that couldn't be read.");
		}
		const name = String(payload.name || "file").slice(0, 200);
		const mime = String(payload.mime ?? "");
		// Downloads are typed as plain bytes, so the browser saves rather than runs them.
		const href = URL.createObjectURL(new Blob([bytes], { type: "application/octet-stream" }));
		const chip = el(
			"div",
			{ class: "chat-chip" },
			el("span", { class: "chat-chip-name" }, name),
			el("span", { class: "chat-chip-size" }, size(bytes.length)),
			el("a", { class: btnClass, href, download: name }, "Download"),
		);
		if (!IMAGE_TYPES.has(mime)) return chip;
		return el(
			"div",
			{ class: "chat-file" },
			el("img", { class: "chat-img", alt: name, src: `data:${mime};base64,${payload.data}` }),
			chip,
		);
	}

	// Only links to a secret on this site are shown as links.
	function secretBody(url) {
		let link = null;
		try {
			link = new URL(url);
		} catch {}
		if (!link || link.origin !== location.origin || !/^\/s\/[A-Za-z0-9_-]{22}$/.test(link.pathname) || !link.hash.startsWith("#k=")) {
			return el("p", { class: "chat-bad" }, "A secret link that doesn't point to this site, so it isn't shown.");
		}
		return el(
			"div",
			{ class: "chat-secret" },
			el("span", { class: "chat-secret-label" }, "Secret link"),
			el("a", { href: link.href, target: "_blank", rel: "noopener noreferrer", class: "chat-secret-url" }, link.href),
			el("span", { class: "chat-secret-hint" }, "Opens once: whoever opens it first uses it up."),
			copyButton(link.href, "Copy link"),
		);
	}

	// ---- Sending --------------------------------------------------------------

	// Queues and encrypts `payload`. It shows up in the log once the relay has
	// put it in order; until then it is kept here and sent again.
	async function send(payload) {
		if (!socket || view?.status !== "ready") throw new Error("Not connected yet.");
		const json = JSON.stringify(payload);
		// Encrypted and base64 once more, the frame is about 1.34 times this.
		if (json.length * 1.4 > MAX_FRAME) throw new Error("That is too large to send.");
		await step((room) => room.send(json, Date.now()));
	}

	// ---- What a message is ---------------------------------------------------

	// A line that reads as code: indented, ending in ; { or }, closing a
	// bracket, a comment, a shell prompt, or starting with a common keyword.
	const CODE_LINE =
		/^(?: {2,}|\t)\S|[;{}]\s*$|^\s*[}\])]|^\s*(?:\/\/|#!|\$ )|^\s*(?:fn|pub|let|const|var|function|def|class|import|from|package|func|return|use|impl|struct|enum|type|interface|async|await|#include|SELECT|INSERT|UPDATE|DELETE|CREATE)\b|=>|::|<\/?[a-z][\w-]*[\s>]/;

	// Things that are almost always credentials: private keys, provider token
	// formats, `NAME_KEY=value` lines, and URLs with a password in them.
	const SECRET_PATTERNS = [
		/-----BEGIN [A-Z ]*PRIVATE KEY-----/,
		/\bgh[opusr]_[A-Za-z0-9]{30,}|\bgithub_pat_\w{40,}/,
		/\bsk-[A-Za-z0-9_-]{20,}|\b[rs]k_live_[A-Za-z0-9]{16,}/,
		/\bxox[abprs]-[A-Za-z0-9-]{10,}/,
		/\bAKIA[0-9A-Z]{16}\b/,
		/\bAIza[0-9A-Za-z_-]{35}\b/,
		/\beyJ[\w-]{10,}\.eyJ[\w-]{10,}\.[\w-]{10,}/,
		/^\s*(?:export\s+)?[A-Z0-9_]*(?:KEY|SECRET|TOKEN|PASSWORD|PASSWD|PWD|CREDENTIALS?)[A-Z0-9_]*\s*[=:]\s*\S/m,
		/\b[a-z][a-z0-9+.-]*:\/\/[^\s:/@]+:[^\s/@]+@/i,
	];

	const looksLikeSecret = (text) => SECRET_PATTERNS.some((pattern) => pattern.test(text));

	// Two or more lines, at least half of them code-like.
	function looksLikeCode(text) {
		const lines = text.split("\n").filter((line) => line.trim());
		if (lines.length < 2) return false;
		return lines.filter((line) => CODE_LINE.test(line)).length * 2 >= lines.length;
	}

	// The message in the box as a payload without the secret decision:
	// {kind: "text", text} or {kind: "code", text, lang?}, or null when empty.
	// A message fenced in ``` is code, with the fence's language if it has one.
	function classify(raw) {
		const fenced = raw.trim().match(/^```([\w+#.-]*)[^\n]*\n([\s\S]*?)\n?```$/);
		if (fenced) {
			const text = fenced[2].replace(/\s+$/, "");
			if (!text.trim()) return null;
			return fenced[1] ? { kind: "code", text, lang: fenced[1] } : { kind: "code", text };
		}
		const text = raw.replace(/^(?:[ \t]*\n)+/, "").replace(/\s+$/, "");
		if (!text.trim()) return null;
		return looksLikeCode(text) ? { kind: "code", text } : { kind: "text", text: text.trim() };
	}

	// An open ``` fence: Enter adds a line instead of sending.
	const inOpenFence = (text) => /^\s*```/.test(text) && (text.match(/```/g) ?? []).length % 2 === 1;

	// ---- Composing ------------------------------------------------------------

	const attached = [];
	// Set once the sender flips the secret toggle themselves, so detection
	// stops overriding them until the box is cleared.
	let secretChosen = false;

	function addFiles(files) {
		for (const file of files) {
			if (file.size > MAX_FILE) {
				composeStatus.textContent = `${file.name || "That file"} is ${size(file.size)}; the limit is 2 MB.`;
				continue;
			}
			attached.push(file);
		}
		showAttached();
		form.text.focus();
	}

	function showAttached() {
		attachedList.hidden = attached.length === 0;
		attachedList.replaceChildren(
			...attached.map((file, index) =>
				el(
					"li",
					{ class: "chat-chip" },
					el("span", { class: "chat-chip-name" }, file.name || "Pasted file"),
					el("span", { class: "chat-chip-size" }, size(file.size)),
					el(
						"button",
						{ type: "button", class: "chat-chip-remove", "data-remove": String(index), "aria-label": `Remove ${file.name || "file"}` },
						"×",
					),
				),
			),
		);
		showDetected();
	}

	// Says what Send will do, and turns the secret toggle on for credentials.
	function showDetected() {
		const text = form.text.value;
		const message = classify(text);
		const secretLike = Boolean(message) && looksLikeSecret(text);
		if (secretToggle && !secretChosen) secretToggle.checked = secretLike;
		const asSecret = Boolean(message) && Boolean(secretToggle?.checked);
		form.text.classList.toggle("chat-mono", asSecret || message?.kind === "code");

		const parts = [];
		if (asSecret) parts.push("secret link");
		else if (message?.kind === "code") parts.push(message.lang ? `code (${message.lang})` : "code");
		if (attached.length) parts.push(attached.length === 1 ? "1 file" : `${attached.length} files`);
		let line = parts.length ? `Sends as ${parts.join(" + ")}` : "";
		if (!secretToggle && secretLike) line = "This looks like a password or key: everyone in the room will see it.";
		detected.textContent = line;
		detected.dataset.tone = !secretToggle && secretLike ? "warn" : "";
	}

	const hasFiles = (event) => [...(event.dataTransfer?.types ?? [])].includes("Files");

	function setUpCompose() {
		form.text.addEventListener("input", () => {
			if (!form.text.value.trim()) secretChosen = false;
			composeStatus.textContent = "";
			showDetected();
		});
		secretToggle?.addEventListener("change", () => {
			secretChosen = true;
			showDetected();
		});

		root.querySelector("[data-chat-attach]").addEventListener("click", () => fileInput.click());
		fileInput.addEventListener("change", () => {
			addFiles([...fileInput.files]);
			fileInput.value = "";
		});
		attachedList.addEventListener("click", (event) => {
			const remove = event.target.closest("[data-remove]");
			if (!remove) return;
			attached.splice(Number(remove.dataset.remove), 1);
			showAttached();
		});

		// Screenshots and copied files paste straight in.
		form.text.addEventListener("paste", (event) => {
			const files = [...(event.clipboardData?.files ?? [])];
			if (!files.length) return;
			event.preventDefault();
			addFiles(files);
		});

		// Files can be dropped anywhere on the room.
		let depth = 0;
		root.addEventListener("dragenter", (event) => {
			if (!hasFiles(event)) return;
			depth++;
			root.dataset.dropping = "";
		});
		root.addEventListener("dragleave", (event) => {
			if (!hasFiles(event)) return;
			if (--depth <= 0) {
				depth = 0;
				delete root.dataset.dropping;
			}
		});
		root.addEventListener("dragover", (event) => {
			if (hasFiles(event)) event.preventDefault();
		});
		root.addEventListener("drop", (event) => {
			if (!hasFiles(event)) return;
			event.preventDefault();
			depth = 0;
			delete root.dataset.dropping;
			addFiles([...event.dataTransfer.files]);
		});

		form.addEventListener("keydown", (event) => {
			if (event.key !== "Enter" || event.target !== form.text || event.isComposing) return;
			if (event.shiftKey && !event.ctrlKey && !event.metaKey) return;
			if (!event.ctrlKey && !event.metaKey && inOpenFence(form.text.value)) return;
			event.preventDefault();
			form.requestSubmit();
		});

		form.addEventListener("submit", async (event) => {
			event.preventDefault();
			if (sendButton.disabled) return;
			sendButton.disabled = true;
			composeStatus.textContent = "";
			try {
				await sendCurrent();
			} catch (error) {
				composeStatus.textContent = error.message || "Couldn't send that.";
			} finally {
				sendButton.disabled = stopped || !(socket && view?.status === "ready");
			}
		});
	}

	// Sends the box's message, then each attached file. Whatever was sent is
	// cleared, so after a failure Send retries only what is left.
	async function sendCurrent() {
		const draft = form.text.value;
		const message = classify(draft);
		if (!message && !attached.length) return;

		if (message) {
			if (secretToggle?.checked) {
				composeStatus.textContent = "Encrypting…";
				const { url } = await E2E.createSecret({ text: message.text, ttlSecs: SECRET_TTL, reads: 1 });
				await send({ kind: "secret", url });
			} else {
				await send(message);
			}
			if (form.text.value === draft) {
				form.text.value = "";
				secretChosen = false;
			}
			composeStatus.textContent = "";
			showDetected();
		}

		while (attached.length) {
			const file = attached[0];
			composeStatus.textContent = "Encrypting…";
			const data = E2E.b64.encode(new Uint8Array(await file.arrayBuffer()));
			await send({ kind: "file", name: file.name || "pasted-file", mime: file.type, size: file.size, data });
			attached.shift();
			showAttached();
		}
		composeStatus.textContent = "";
	}

	// ---- Members: guest links and the room link -------------------------------

	function setUpMemberActions() {
		const panel = document.querySelector("[data-guest-panel]");
		const field = panel.querySelector("[data-guest-link]");
		const status = panel.querySelector("[data-guest-status]");
		const revoke = panel.querySelector("[data-revoke-guest]");
		const share = document.querySelector("[data-share-guest]");
		let token = null;

		share?.addEventListener("click", async () => {
			share.disabled = true;
			try {
				const response = await fetch(guestsUrl, { method: "POST" });
				if (!response.ok) throw new Error(await E2E.errorMessage(response, "Couldn't make a guest link."));
				const link = await response.json();
				token = link.token;
				field.value = `${location.origin}${link.path}`;
				status.textContent = "New link made. Earlier guest links still work until they expire or you revoke them.";
				revoke.disabled = false;
				panel.hidden = false;
				field.select();
			} catch (error) {
				panel.hidden = false;
				status.textContent = error.message;
			} finally {
				share.disabled = false;
			}
		});

		revoke.addEventListener("click", async () => {
			if (!token) return;
			revoke.disabled = true;
			const response = await fetch(`${guestsUrl}/${token}/revoke`, { method: "POST" });
			if (response.ok) {
				token = null;
				field.value = "";
				status.textContent =
					"Revoked. Nobody new can join with that link. Remove any device it already let in under Devices.";
			} else {
				revoke.disabled = false;
				status.textContent = await E2E.errorMessage(response, "Couldn't revoke the link. Try again.");
			}
		});

		const copyRoom = document.querySelector("[data-copy-room]");
		copyRoom?.addEventListener("click", async () => {
			await navigator.clipboard.writeText(location.origin + location.pathname);
			const label = copyRoom.querySelector("b");
			const original = label.textContent;
			label.textContent = copyRoom.dataset.copied;
			setTimeout(() => {
				label.textContent = original;
			}, 1500);
		});
	}

	// ---- Guests: a name first -------------------------------------------------

	function setUpGuestJoin(join) {
		const status = join.querySelector("[data-chat-join-status]");
		join.addEventListener("submit", (event) => {
			event.preventDefault();
			const input = join.elements.namedItem("name");
			const name = input.value.trim();
			if (!name || [...name].length > 40) {
				status.textContent = "Enter a name of 1 to 40 characters.";
				input.focus();
				return;
			}
			guestName = name;
			join.hidden = true;
			document.querySelector("[data-chat-room]").hidden = false;
			start();
			form.text.focus();
		});
	}

	// ---- Lobby ----------------------------------------------------------------

	function setUpLobby() {
		document.querySelector("[data-new-room]")?.addEventListener("click", () => {
			const id = E2E.b64url.encode(E2E.randomBytes(16));
			location.assign(`/admin/chat/${id}`);
		});

		const opener = document.querySelector("[data-open-room]");
		opener?.addEventListener("submit", (event) => {
			event.preventDefault();
			const status = opener.querySelector("[data-open-status]");
			let url = null;
			try {
				url = new URL(opener.link.value.trim(), location.origin);
			} catch {}
			const roomPath = /^\/(admin\/chat\/[A-Za-z0-9_-]{22}|chat\/[A-Za-z0-9_-]{22}\/join\/[A-Za-z0-9_-]{43})$/;
			if (!url || url.origin !== location.origin || !roomPath.test(url.pathname)) {
				status.textContent = "That isn't a room link from this site.";
				return;
			}
			location.assign(url.pathname);
		});
	}
})();
