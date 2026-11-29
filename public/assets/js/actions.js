// Small page behaviours that used to be inline `onclick`/`<script>` code, kept
// here so the CSP can forbid inline scripts. Clicks are delegated from the
// document, so buttons in htmx-swapped fragments work too.
//
//   data-action="reload"            reloads the page
//   data-action="back"              goes back in history (the link's href is the no-JS fallback)
//   data-action="copy" data-copy-from="<id>"
//                                   copies the value of the input with that id
//   data-action="copy" data-copy-text="<text>"
//                                   copies that text
//   data-copied="<label>"           on a copy button: shows that label for a moment
//                                   after copying
//   data-fill="time" / "user-agent" / "path"
//                                   filled with the current time / the browser's user agent /
//                                   the page's path
//   data-fill="local-time"          the time in Sri Lanka (HH:MM), kept current; its closest
//                                   [data-local-time] wrapper is unhidden once filled
//   data-form-success               on an htmx response fragment: the form that sent the
//                                   request is cleared (other outcomes keep what was typed)
(() => {
	document.addEventListener("click", (event) => {
		const target = event.target.closest?.("[data-action]");
		switch (target?.dataset.action) {
			case "reload":
				window.location.reload();
				break;
			case "back":
				event.preventDefault();
				history.back();
				break;
			case "copy": {
				const text =
					target.dataset.copyText ?? document.getElementById(target.dataset.copyFrom)?.value;
				if (text) navigator.clipboard.writeText(text).then(() => showCopied(target));
				break;
			}
		}
	});

	function showCopied(button) {
		const label = button.dataset.copied;
		if (!label || button.textContent === label) return;
		const original = button.textContent;
		button.textContent = label;
		setTimeout(() => {
			button.textContent = original;
		}, 1500);
	}

	for (const element of document.querySelectorAll("[data-fill]")) {
		if (element.dataset.fill === "time") element.textContent = new Date().toISOString();
		if (element.dataset.fill === "user-agent") element.textContent = navigator.userAgent;
		if (element.dataset.fill === "path") element.textContent = location.pathname;
		if (element.dataset.fill === "local-time") showLocalTime(element);
	}

	// The time where Vinuka is; pages are edge-cached, so it is filled here.
	function showLocalTime(element) {
		let format;
		try {
			format = new Intl.DateTimeFormat("en-GB", {
				timeZone: "Asia/Colombo",
				hour: "2-digit",
				minute: "2-digit",
			});
		} catch {
			return;
		}
		const tick = () => {
			element.textContent = format.format(new Date());
		};
		tick();
		setInterval(tick, 30_000);
		const wrapper = element.closest("[data-local-time]");
		if (wrapper) wrapper.hidden = false;
	}

	// Fires after htmx has swapped the response into its target.
	document.addEventListener("htmx:afterRequest", (event) => {
		const { elt, target } = event.detail;
		if (target?.querySelector("[data-form-success]")) elt.closest("form")?.reset();
	});
})();
