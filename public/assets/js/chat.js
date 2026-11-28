// Ephemeral, end-to-end encrypted chat (needs e2e.js). Three pages use it:
//
// - /admin/chat ([data-new-room], [data-open-room]): makes a room id (16
//   random bytes) and key (32 bytes) here and opens /admin/chat/{room}#k={key},
//   or opens a pasted room link.
// - /admin/chat/{room} and the guest page /chat/{room}/join/{token}
//   ([data-chat], templates/chat/client.html): the room itself. Guests first
//   give a name ([data-chat-join]).
//
// The room: POST the page's ticket URL for a 60-second ticket, then open
// ws(s)://<host>/chat/ws/{room}?t={ticket} on the Cloudflare Worker, which
// relays frames to whoever is connected and stores nothing:
//   send     {"t":"msg","id":<uuid>,"body":<base64 iv||ciphertext>} and {"t":"ping"} every 25 s
//   receive  {"t":"msg","id","from","kind","at","body"} (own messages echo back),
//            {"t":"presence","members":[{name,kind}]}, {"t":"pong"}, {"t":"error","code"}
// Each body decrypts (AES-GCM, room key from `#k=`) to JSON
// {"kind":"text"|"code"|"file"|"secret", text?, lang?, name?, mime?, size?, data?, url?}.
// Dropped connections reconnect with a fresh ticket and exponential backoff.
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

	setUpLobby();

	const root = document.querySelector("[data-chat]");
	if (!root) return;

	const ticketUrl = root.dataset.ticketUrl;
	const guestsUrl = root.dataset.guestsUrl;
	const btnClass = root.dataset.kitBtn;
	const isMember = Boolean(guestsUrl);
	const raw = E2E.fragmentKey();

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

	if (!raw) {
		root.querySelector("[data-chat-nokey]").hidden = false;
		setState("bad", "No key");
		for (const control of form.elements) control.disabled = true;
		return;
	}

	let key = null;
	let socket = null;
	let pingTimer = 0;
	let attempt = 0;
	let failedOpens = 0;
	let stopped = false;
	let guestName = "";
	let previous = null;
	const sentIds = new Set();
	// Frames are handled one at a time, so a large file decrypting cannot let
	// a later message jump ahead of it.
	let handled = Promise.resolve();

	setUpCompose();
	if (isMember) setUpMemberActions();

	const join = document.querySelector("[data-chat-join]");
	if (join) {
		setUpGuestJoin(join);
	} else {
		start();
	}

	async function start() {
		key = await E2E.aesKey(raw);
		connect();
	}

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
		setState("wait", attempt ? "Reconnecting…" : "Connecting…");
		let issued;
		try {
			issued = await ticket();
		} catch (error) {
			if (error instanceof Fatal) return stop(error.message);
			return retry();
		}
		const scheme = location.protocol === "https:" ? "wss" : "ws";
		const ws = new WebSocket(`${scheme}://${location.host}${issued.ws}?t=${encodeURIComponent(issued.ticket)}`);
		let opened = false;
		ws.addEventListener("open", () => {
			opened = true;
			attempt = 0;
			failedOpens = 0;
			socket = ws;
			setState("ok", "Connected");
			sendButton.disabled = false;
			pingTimer = setInterval(() => ws.send('{"t":"ping"}'), PING_MS);
		});
		ws.addEventListener("message", (event) => {
			handled = handled.then(() => receive(event.data));
		});
		ws.addEventListener("close", () => {
			clearInterval(pingTimer);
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

	async function receive(data) {
		let frame;
		try {
			frame = JSON.parse(data);
		} catch {
			return;
		}
		if (frame.t === "presence") showPresence(frame.members ?? []);
		else if (frame.t === "msg") showMessage(frame);
		else if (frame.t === "error") showRelayError(frame.code);
	}

	function showRelayError(code) {
		composeStatus.textContent =
			{
				too_large: "That was too large for the relay.",
				rate_limited: "Slow down: up to 20 messages every 10 seconds.",
				bad_frame: "The relay refused that message.",
			}[code] ?? "The relay refused that message.";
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

	async function showMessage(frame) {
		let payload;
		try {
			const plain = await E2E.open(key, E2E.b64.decode(frame.body));
			payload = JSON.parse(new TextDecoder().decode(plain));
		} catch {
			payload = null;
		}
		const at = new Date(typeof frame.at === "number" ? frame.at : Date.now());
		const mine = sentIds.delete(frame.id);
		const from = String(frame.from ?? "");
		append(
			el(
				"li",
				{ class: "chat-msg", "data-kind": frame.kind, "data-mine": mine ? "" : null },
				el("span", { class: "chat-rn", "aria-hidden": "true" }, initials(from)),
				el(
					"div",
					{ class: "chat-msg-main" },
					el(
						"p",
						{ class: "chat-msg-hd" },
						el("b", null, from),
						frame.kind === "guest" ? el("span", { class: "chat-tag" }, "Guest") : null,
						mine ? el("span", { class: "chat-tag" }, "You") : null,
						el(
							"time",
							{ datetime: at.toISOString() },
							at.toLocaleTimeString(undefined, { hour: "2-digit", minute: "2-digit" }),
						),
					),
					payload ? body(payload) : el("p", { class: "chat-bad" }, "Couldn't decrypt this message: it was sent with a different key."),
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

	async function send(payload) {
		if (!socket || socket.readyState !== WebSocket.OPEN) throw new Error("Not connected yet.");
		const sealed = await E2E.seal(key, new TextEncoder().encode(JSON.stringify(payload)));
		const id = crypto.randomUUID();
		const frame = JSON.stringify({ t: "msg", id, body: E2E.b64.encode(sealed) });
		if (frame.length > MAX_FRAME) throw new Error("That is too large to send.");
		sentIds.add(id);
		socket.send(frame);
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
				sendButton.disabled = !socket;
			}
		});
	}

	// Sends the box's message, then each attached file. Whatever was sent is
	// cleared, so after a failure Send retries only what is left.
	async function sendCurrent() {
		const message = classify(form.text.value);
		if (!message && !attached.length) return;

		if (message) {
			if (secretToggle?.checked) {
				composeStatus.textContent = "Encrypting…";
				const { url } = await E2E.createSecret({ text: message.text, ttlSecs: SECRET_TTL, reads: 1 });
				await send({ kind: "secret", url });
			} else {
				await send(message);
			}
			form.text.value = "";
			secretChosen = false;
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
				field.value = `${location.origin}${link.path}#k=${E2E.b64url.encode(raw)}`;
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
				status.textContent = "Revoked. Nobody new can join with that link.";
			} else {
				revoke.disabled = false;
				status.textContent = await E2E.errorMessage(response, "Couldn't revoke the link. Try again.");
			}
		});

		const copyRoom = document.querySelector("[data-copy-room]");
		copyRoom?.addEventListener("click", async () => {
			await navigator.clipboard.writeText(location.href);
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
			const roomKey = E2E.b64url.encode(E2E.randomBytes(32));
			location.assign(`/admin/chat/${id}#k=${roomKey}`);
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
			if (!/^#k=[A-Za-z0-9_-]{43}$/.test(url.hash)) {
				status.textContent = "That link is missing its key (the part after #k=). Ask for the full link.";
				return;
			}
			location.assign(url.pathname + url.hash);
		});
	}
})();
