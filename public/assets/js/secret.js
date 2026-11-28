// One-time secret links (needs e2e.js). Two pages:
//
// - /admin/secrets ([data-secret-create]): encrypts the secret here, stores
//   only ciphertext (POST /api/secrets) and shows the link with its key.
// - /s/{id} ([data-secret-reveal]): on Reveal, POST /api/secrets/{id}/open
//   (uses one open) and decrypts with the key in `#k=`. The ciphertext stays
//   in memory, so a mistyped passphrase can be retried without using another
//   open. Loading the page never opens the secret.
(() => {
	// The server caps ciphertext at 64 KiB; GCM adds 16 bytes.
	const MAX_SECRET_BYTES = 64 * 1024 - 16;

	const create = document.querySelector("[data-secret-create]");
	if (create) setUpCreate(create);
	const reveal = document.querySelector("[data-secret-reveal]");
	if (reveal) setUpReveal(reveal);

	function plural(n, word) {
		return `${n} ${word}${n === 1 ? "" : "s"}`;
	}

	function when(unixSecs) {
		return new Date(unixSecs * 1000).toLocaleString(undefined, {
			weekday: "short",
			day: "numeric",
			month: "short",
			hour: "2-digit",
			minute: "2-digit",
		});
	}

	function setUpCreate(form) {
		const status = form.querySelector("[data-secret-status]");
		const button = form.querySelector("button[type=submit]");
		const result = document.querySelector("[data-secret-result]");
		const link = result.querySelector("[data-secret-link]");
		const summary = result.querySelector("[data-secret-summary]");

		form.addEventListener("submit", async (event) => {
			event.preventDefault();
			const text = form.secret.value;
			if (!text.trim()) {
				status.textContent = "Write the secret first.";
				form.secret.focus();
				return;
			}
			if (new TextEncoder().encode(text).length > MAX_SECRET_BYTES) {
				status.textContent = "That is too long: secrets can be up to 64 KB.";
				return;
			}
			const reads = Number(form.reads.value);
			const ttlSecs = Number(form.ttl.value);
			const passphrase = form.passphrase.value;
			button.disabled = true;
			status.textContent = passphrase ? "Encrypting with your passphrase…" : "Encrypting…";
			try {
				const { url, expiresAt } = await E2E.createSecret({ text, passphrase, ttlSecs, reads });
				// Keep no plaintext on the page once the link exists.
				form.reset();
				status.textContent = "";
				link.value = url;
				summary.textContent =
					`Opens ${reads === 1 ? "once" : plural(reads, "time")}` +
					`${passphrase ? ", with the passphrase" : ""}. Expires ${when(expiresAt)}.`;
				form.hidden = true;
				result.hidden = false;
				result.querySelector("h2").focus();
			} catch (error) {
				status.textContent = error.message || "Couldn't create the secret.";
			} finally {
				button.disabled = false;
			}
		});

		result.querySelector("[data-secret-again]").addEventListener("click", () => {
			link.value = "";
			result.hidden = true;
			form.hidden = false;
			form.secret.focus();
		});
	}

	function setUpReveal(form) {
		const id = form.dataset.secretReveal;
		const status = form.querySelector("[data-secret-status]");
		const button = form.querySelector("button[type=submit]");
		const shown = document.querySelector("[data-secret-shown]");
		const left = document.querySelector("[data-secret-left]");
		const raw = E2E.fragmentKey();
		// The opened secret, kept for passphrase retries.
		let opened = null;

		if (!raw) {
			status.textContent =
				"This link is missing its key (the part after #k=), so the secret can't be decrypted. Ask for the full link.";
			button.disabled = true;
			return;
		}

		form.addEventListener("submit", async (event) => {
			event.preventDefault();
			button.disabled = true;
			status.textContent = "Opening…";
			try {
				if (!opened) {
					const response = await fetch(`/api/secrets/${encodeURIComponent(id)}/open`, { method: "POST" });
					if (response.status === 404) {
						status.textContent =
							"This secret is gone: it expired or was already opened as many times as allowed.";
						return;
					}
					if (!response.ok) {
						status.textContent = await E2E.errorMessage(response, "Couldn't open the secret. Try again.");
						button.disabled = false;
						return;
					}
					opened = await response.json();
					// The band's count is now one open out of date.
					if (left) left.textContent = `Fetched. ${remaining()}`;
				}
				const passphrase = form.passphrase?.value ?? "";
				const salt = opened.salt ? E2E.b64.decode(opened.salt) : null;
				const key = await E2E.secretKey(raw, salt, passphrase);
				let text;
				try {
					const plain = await crypto.subtle.decrypt(
						{ name: "AES-GCM", iv: E2E.b64.decode(opened.iv) },
						key,
						E2E.b64.decode(opened.ct),
					);
					text = new TextDecoder().decode(plain);
				} catch {
					status.textContent = salt
						? "That passphrase doesn't match. Try again: retrying doesn't use another open."
						: "This link's key doesn't match the secret, so it can't be decrypted.";
					button.disabled = !salt;
					form.passphrase?.select();
					return;
				}
				show(text);
			} catch {
				status.textContent = "Couldn't open the secret. Check your connection and try again.";
				button.disabled = false;
			}
		});

		// What is left after this open.
		function remaining() {
			return opened.reads_left === 0
				? "That was its last open: it is now deleted from the server."
				: `It can be opened ${opened.reads_left === 1 ? "once more" : `${opened.reads_left} more times`} until ${when(opened.expires_at)}.`;
		}

		function show(text) {
			const after = remaining();
			shown.querySelector("[data-secret-text]").value = text;
			shown.querySelector("[data-secret-after]").textContent = after;
			if (left) {
				left.textContent =
					opened.reads_left === 0
						? "Revealed. Copy it now: once you leave this page it is gone for good."
						: "Revealed.";
			}
			opened = null;
			form.hidden = true;
			shown.hidden = false;
			shown.querySelector("h2").focus();
		}
	}
})();
