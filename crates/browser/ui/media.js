// Runs inside a website when the person looks at or uses the media panel. Says what plays, after doing what was asked.
(async (action, value) => {
  const all = [...document.querySelectorAll("video, audio")].filter(m => m.currentSrc || m.srcObject);
  const size = m => m.clientWidth * m.clientHeight;
  const best = all.sort((a, b) => (a.paused - b.paused) || (a.muted - b.muted) || size(b) - size(a))[0];
  if (!best) return null;
  const live = !Number.isFinite(best.duration);
  if (action === "toggle") { if (best.paused) await best.play().catch(() => {}); else best.pause(); }
  if (action === "skip" && !live) best.currentTime = Math.max(0, Math.min(best.duration, best.currentTime + value));
  if (action === "seek" && !live) best.currentTime = Math.max(0, Math.min(best.duration, value));
  if (action === "volume") { best.volume = Math.max(0, Math.min(1, value)); if (value > 0) best.muted = false; }
  if (action === "float") await (document.pictureInPictureElement ? document.exitPictureInPicture() : best.requestPictureInPicture()).catch(() => {});
  const says = navigator.mediaSession?.metadata;
  return {
    title: String(says?.title || document.title), artist: String(says?.artist || ""), paused: best.paused, at: best.currentTime || 0,
    length: live ? 0 : best.duration || 0, volume: best.muted ? 0 : best.volume,
    picture: best.tagName === "VIDEO" && document.pictureInPictureEnabled && !best.disablePictureInPicture,
  };
})
