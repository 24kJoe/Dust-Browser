(() => {
  addEventListener("keydown", event => {
    if (event.key !== "F11" || event.ctrlKey || event.shiftKey || event.altKey || event.metaKey) return;
    event.preventDefault();
    event.stopImmediatePropagation();
    if (document.fullscreenElement) {
      document.exitFullscreen().catch(() => {});
      return;
    }
    const videos = [...document.querySelectorAll("video")].filter(v => v.getBoundingClientRect().width > 0);
    const area = v => v.clientWidth * v.clientHeight;
    videos.sort((a, b) => Number(a.paused) - Number(b.paused) || area(b) - area(a));
    const element = videos[0] ?? document.documentElement;
    element?.requestFullscreen().catch(() => {});
  }, true);
})();
