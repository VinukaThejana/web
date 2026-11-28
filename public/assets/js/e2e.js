// End-to-end encryption helpers shared by chat.js and secret.js (load this
// first; both are deferred, so they run in order). Everything uses WebCrypto:
// AES-256-GCM with a fresh 12-byte IV per message, keys carried only in the
// URL fragment (`#k=<base64url>`), which browsers never send to a server.
//
//   E2E.fragmentKey()             the 32-byte key in `#k=`, or null
//   E2E.aesKey(raw)               a CryptoKey for 32 raw bytes
//   E2E.seal(key, bytes)          iv || ciphertext
//   E2E.open(key, sealed)         plaintext bytes (throws if tampered or wrong key)
//   E2E.createSecret({...})       encrypts and stores a one-time secret, returns its link
//   E2E.secretKey(raw, salt, pw)  the AES key of a secret (PBKDF2 when it has a passphrase)
//   E2E.b64 / E2E.b64url          encode(bytes) and decode(text)
//   E2E.errorMessage(res, text)   the server's JSON `message`, or `text`
(() => {
	const IV_BYTES = 12;
	const KEY_BYTES = 32;
	const PBKDF2_ITERATIONS = 210_000;

	// Bytes to base64 in chunks, so megabyte files don't overflow the call stack.
	function toBase64(bytes) {
		let binary = "";
		for (let i = 0; i < bytes.length; i += 0x8000) {
			binary += String.fromCharCode.apply(null, bytes.subarray(i, i + 0x8000));
		}
		return btoa(binary);
	}

	function fromBase64(text) {
		const binary = atob(text);
		const bytes = new Uint8Array(binary.length);
		for (let i = 0; i < binary.length; i++) bytes[i] = binary.charCodeAt(i);
		return bytes;
	}

	const b64 = { encode: toBase64, decode: fromBase64 };
	const b64url = {
		encode: (bytes) => toBase64(bytes).replace(/\+/g, "-").replace(/\//g, "_").replace(/=+$/, ""),
		decode: (text) => fromBase64(text.replace(/-/g, "+").replace(/_/g, "/")),
	};

	const randomBytes = (n) => crypto.getRandomValues(new Uint8Array(n));

	function concat(a, b) {
		const out = new Uint8Array(a.length + b.length);
		out.set(a);
		out.set(b, a.length);
		return out;
	}

	function fragmentKey() {
		const value = new URLSearchParams(location.hash.slice(1)).get("k");
		if (!value || !/^[A-Za-z0-9_-]+$/.test(value)) return null;
		try {
			const raw = b64url.decode(value);
			return raw.length === KEY_BYTES ? raw : null;
		} catch {
			return null;
		}
	}

	const aesKey = (raw) => crypto.subtle.importKey("raw", raw, "AES-GCM", false, ["encrypt", "decrypt"]);

	async function seal(key, bytes) {
		const iv = randomBytes(IV_BYTES);
		const ct = await crypto.subtle.encrypt({ name: "AES-GCM", iv }, key, bytes);
		return concat(iv, new Uint8Array(ct));
	}

	async function open(key, sealed) {
		const iv = sealed.subarray(0, IV_BYTES);
		const ct = sealed.subarray(IV_BYTES);
		return new Uint8Array(await crypto.subtle.decrypt({ name: "AES-GCM", iv }, key, ct));
	}

	// A secret's key: the raw key itself, or with a passphrase PBKDF2-SHA256
	// over raw key || passphrase (UTF-8) with the secret's 16-byte salt.
	async function secretKey(raw, salt, passphrase) {
		if (!salt) return aesKey(raw);
		const material = concat(raw, new TextEncoder().encode(passphrase));
		const base = await crypto.subtle.importKey("raw", material, "PBKDF2", false, ["deriveKey"]);
		return crypto.subtle.deriveKey(
			{ name: "PBKDF2", hash: "SHA-256", salt, iterations: PBKDF2_ITERATIONS },
			base,
			{ name: "AES-GCM", length: 256 },
			false,
			["encrypt", "decrypt"],
		);
	}

	async function errorMessage(response, fallback) {
		try {
			const body = await response.json();
			if (typeof body.message === "string" && body.message) return body.message;
		} catch {}
		return fallback;
	}

	// Encrypts `text` here and stores only {ct, iv, salt} with POST
	// /api/secrets (needs an admin session). Returns {url, expiresAt}: the
	// link carries the key after `#k=`.
	async function createSecret({ text, passphrase = "", ttlSecs, reads }) {
		const raw = randomBytes(KEY_BYTES);
		const salt = passphrase ? randomBytes(16) : null;
		const key = await secretKey(raw, salt, passphrase);
		const iv = randomBytes(IV_BYTES);
		const ct = new Uint8Array(
			await crypto.subtle.encrypt({ name: "AES-GCM", iv }, key, new TextEncoder().encode(text)),
		);
		const response = await fetch("/api/secrets", {
			method: "POST",
			headers: { "content-type": "application/json" },
			body: JSON.stringify({
				ct: toBase64(ct),
				iv: toBase64(iv),
				salt: salt ? toBase64(salt) : null,
				ttl_secs: ttlSecs,
				reads,
			}),
		});
		if (!response.ok) {
			throw new Error(await errorMessage(response, `Couldn't create the secret (${response.status}).`));
		}
		const { id, expires_at } = await response.json();
		return { url: `${location.origin}/s/${id}#k=${b64url.encode(raw)}`, expiresAt: expires_at };
	}

	window.E2E = Object.freeze({
		b64,
		b64url,
		randomBytes,
		fragmentKey,
		aesKey,
		seal,
		open,
		secretKey,
		createSecret,
		errorMessage,
	});
})();
