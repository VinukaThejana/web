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
