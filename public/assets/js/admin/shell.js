// The admin shell (templates/admin/layout.html). On phones the section tabs
// scroll sideways; bring the current one into view so it is never hidden
// off-screen. Instant, not smooth: it runs as the page loads.
(() => {
	const current = document.querySelector(".adm-tabs [aria-current='page']");
	const tabs = current?.parentElement;
	if (!tabs || tabs.scrollWidth <= tabs.clientWidth) return;
	const left = current.getBoundingClientRect().left - tabs.getBoundingClientRect().left;
	tabs.scrollLeft += left - (tabs.clientWidth - current.offsetWidth) / 2;
})();

// Signing out also deletes what this browser saved of chat rooms (chat.js).
(() => {
	const form = document.querySelector("form[action='/admin/logout']");
	form?.addEventListener("submit", (event) => {
		event.preventDefault();
		let left = false;
		const leave = () => {
			if (left) return;
			left = true;
			form.submit();
		};
		const deleting = indexedDB.deleteDatabase("vinuka-chat");
		deleting.onsuccess = leave;
		deleting.onerror = leave;
		setTimeout(leave, 1500);
	});
})();
