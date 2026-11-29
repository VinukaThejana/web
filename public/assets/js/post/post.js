  // Post page behaviour: builds the table of contents from the post's h2/h3
  // headings and adds a copy button to each code block. Served minified as
  // post.min.js (`bun build --minify`); keep the two in sync.
  document.addEventListener('DOMContentLoaded', function() {
    const toc = document.getElementById('toc');
    const tocList = document.getElementById('toc-list');
    const headings = document.querySelectorAll('.prose h2, .prose h3');

    if (headings.length > 0 && toc && tocList) {
      headings.forEach((heading, index) => {
        if (!heading.id) {
          const headingText = heading.textContent.trim();
          heading.id = headingText
            .toLowerCase()
            .replace(/[^\w\s-]/g, '')
            .replace(/\s+/g, '-');
          heading.id += `-${index}`;
        }

        // Plain in-page links: the browser scrolls to the heading (honouring
        // scroll-margin-top) and moves keyboard focus there too.
        const listItem = document.createElement('li');
        const link = document.createElement('a');
        link.href = `#${heading.id}`;
        link.textContent = heading.textContent.trim();
        link.setAttribute('data-heading-id', heading.id);

        if (heading.tagName.toLowerCase() === 'h3') {
          link.classList.add('toc-h3');
        }

        listItem.appendChild(link);
        tocList.appendChild(listItem);
      });

      // A sidebar on wide screens (always open), collapsed above the post otherwise.
      const wide = window.matchMedia('(min-width: 1024px)');
      const syncOpen = () => { toc.open = wide.matches; };
      wide.addEventListener('change', syncOpen);
      syncOpen();
      toc.hidden = false;

      const tocLinks = document.querySelectorAll('.toc-list a');

      const highlightTocOnScroll = () => {
        const scrollPos = window.scrollY + 100;
        // Before the first heading scrolls past, the first one is current.
        let currentHeadingId = headings[0].id;

        headings.forEach(heading => {
          const headingTop = heading.getBoundingClientRect().top + window.scrollY;

          if (headingTop <= scrollPos) {
            currentHeadingId = heading.id;
          }
        });

        tocLinks.forEach(link => {
          const active = link.getAttribute('data-heading-id') === currentHeadingId;
          link.classList.toggle('active', active);
          if (active) {
            link.setAttribute('aria-current', 'location');
          } else {
            link.removeAttribute('aria-current');
          }
        });
      };

      window.addEventListener('scroll', highlightTocOnScroll, { passive: true });

      highlightTocOnScroll();
    }

    const codeBlocks = document.querySelectorAll('pre code');

    codeBlocks.forEach((codeBlock, index) => {
      const pre = codeBlock.parentElement;
      codeBlock.tabIndex = 0; // lets keyboard users scroll long lines

      // The button sits on a wrapper around the <pre>, so it stays put while
      // long lines scroll horizontally inside the <pre>.
      const wrapper = document.createElement('div');
      wrapper.className = 'code-block';
      pre.before(wrapper);
      wrapper.appendChild(pre);

      const copyButton = document.createElement('button');
      copyButton.type = 'button';
      copyButton.className = 'copy-button';
      copyButton.setAttribute('aria-label', 'Copy code');
      copyButton.setAttribute('data-index', index);

      copyButton.innerHTML = `
        <svg class="copy-icon" aria-hidden="true" xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">
          <rect x="9" y="9" width="13" height="13" rx="2" ry="2"></rect>
          <path d="M5 15H4a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2h9a2 2 0 0 1 2 2v1"></path>
        </svg>
        <svg class="check-icon" aria-hidden="true" xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">
          <polyline points="20 6 9 17 4 12"></polyline>
        </svg>
        <span>Copy</span>
      `;

      wrapper.appendChild(copyButton);

      copyButton.addEventListener('click', () => {
        const code = codeBlock.textContent;

        navigator.clipboard.writeText(code).then(() => {
          copyButton.classList.add('copied');
          copyButton.querySelector('span').textContent = 'Copied!';

          setTimeout(() => {
            copyButton.classList.remove('copied');
            copyButton.querySelector('span').textContent = 'Copy';
          }, 2000);
        }).catch(err => {
          console.error('Failed to copy code: ', err);
          copyButton.querySelector('span').textContent = 'Failed';

          setTimeout(() => {
            copyButton.querySelector('span').textContent = 'Copy';
          }, 2000);
        });
      });
    });
  });
