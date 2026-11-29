// Loads Cloudflare Turnstile only once a visitor starts using a form, instead
// of on every page view. A form opts in with a `.cf-turnstile[data-sitekey]`
// placeholder; its widget is rendered (explicit mode) on the first focus inside
// the form. The widget adds the `cf-turnstile-response` field to the form as
// before, and the page's own code can keep using the global `turnstile` API.
//
// htmx requests from such a form wait (up to 30 s) for the token, so a click
// that beats the challenge still sends one. Tokens are single-use and the
// server spends one on every submission, so the widget is reset after each
// response: a retry after a captcha or validation error gets a fresh token.
(() => {
	const API = "https://challenges.cloudflare.com/turnstile/v0/api.js?render=explicit";
	const TOKEN_FIELD = "cf-turnstile-response";
	const TOKEN_TIMEOUT_MS = 30000;

	/** @type {Promise<any> | undefined} */
	let api;
	/** @type {WeakMap<HTMLFormElement, Promise<string | undefined>>} form -> widget id */
	const widgets = new WeakMap();
	/** @type {WeakSet<HTMLFormElement>} forms with an htmx request waiting for a token */
	const waiting = new WeakSet();

	function loadApi() {
		api ??= new Promise((resolve, reject) => {
			const script = document.createElement("script");
			script.src = API;
			script.async = true;
			script.onload = () => resolve(window.turnstile);
			script.onerror = () => {
				api = undefined; // let the next focus retry
				reject(new Error("failed to load Turnstile"));
			};
			document.head.append(script);
		});
		return api;
	}

	/** The form's Turnstile placeholder, if it has one. */
	function placeholder(form) {
		return form?.querySelector(".cf-turnstile[data-sitekey]") ?? null;
	}

	/** Renders the form's widget once; resolves with its widget id. */
	function render(form) {
		let widget = widgets.get(form);
		if (!widget) {
			const element = placeholder(form);
			widget = loadApi().then((turnstile) =>
				turnstile.render(element, { sitekey: element.dataset.sitekey }),
			);
			widget.catch(() => widgets.delete(form));
			widgets.set(form, widget);
		}
		return widget;
	}

	function hasToken(form) {
		return Boolean(new FormData(form).get(TOKEN_FIELD));
	}

	async function waitForToken(form) {
		await render(form);
		const deadline = Date.now() + TOKEN_TIMEOUT_MS;
		while (!hasToken(form) && Date.now() < deadline) {
			await new Promise((resolve) => setTimeout(resolve, 250));
		}
	}

	document.addEventListener("focusin", (event) => {
		const form = event.target.closest?.("form");
		if (placeholder(form)) render(form).catch(console.error);
	});

	document.addEventListener("htmx:confirm", (event) => {
		const form = event.target.closest?.("form");
		if (!placeholder(form) || hasToken(form)) return;

		event.preventDefault();
		if (waiting.has(form)) return; // a repeated click while we wait
		waiting.add(form);
		waitForToken(form)
			.catch(console.error)
			.finally(() => {
				waiting.delete(form);
				// Without a token the server answers with its captcha error.
				event.detail.issueRequest(true);
			});
	});

	document.addEventListener("htmx:afterRequest", (event) => {
		const widget = widgets.get(event.detail.elt.closest?.("form"));
		if (!widget) return;
		Promise.all([loadApi(), widget])
			.then(([turnstile, id]) => turnstile.reset(id))
			.catch(console.error);
	});
})();
