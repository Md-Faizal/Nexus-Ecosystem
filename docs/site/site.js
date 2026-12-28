(() => {
  const search = document.getElementById('nav-search');
  const links = Array.from(document.querySelectorAll('.rail nav a'));
  const sections = links
    .map((a) => document.querySelector(a.getAttribute('href')))
    .filter(Boolean);

  if (search) {
    search.addEventListener('input', () => {
      const q = search.value.trim().toLowerCase();
      links.forEach((a) => {
        const match = !q || a.textContent.toLowerCase().includes(q);
        a.style.display = match ? '' : 'none';
      });
    });
  }

  const updateActive = () => {
    const pos = window.scrollY + 120;
    let current = sections[0];
    for (const sec of sections) {
      if (sec.offsetTop <= pos) current = sec;
    }
    links.forEach((a) => {
      a.classList.toggle('active', current && a.getAttribute('href') === `#${current.id}`);
    });
  };

  window.addEventListener('scroll', updateActive, { passive: true });
  updateActive();
})();
