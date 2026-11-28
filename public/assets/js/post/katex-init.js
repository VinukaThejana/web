// Renders the `span.math` elements the markdown renderer emits; loaded
// (deferred) after KaTeX, so the document is already parsed.
document.querySelectorAll("span.math").forEach((element) => {
	katex.render(element.textContent, element, {
		displayMode: element.classList.contains("math-display"),
		throwOnError: false,
		output: "html",
	});
});
