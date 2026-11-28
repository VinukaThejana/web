// Copies an object's public URL (from `data-copy-url`) when its Copy button is clicked.
document.querySelectorAll("[data-copy-url]").forEach((button) => {
	button.addEventListener("click", () => {
		navigator.clipboard.writeText(button.dataset.copyUrl);
	});
});
