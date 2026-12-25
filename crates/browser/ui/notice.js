// Runs in the page's own world. The engine only hands over notifications that a page shows itself, so those a page
// sends through its service worker are shown the same way. Without permission everything stays as it is.
(() => {
  const Worker = window.ServiceWorkerRegistration, Notice = window.Notification;
  if (!Worker?.prototype.showNotification || !Notice) return;
  const own = Worker.prototype.showNotification, { apply } = Reflect;
  const { showNotification } = { showNotification(title, options = {}) {
    if (!(this instanceof Worker) || !arguments.length || Notice.permission !== "granted") return apply(own, this, arguments);
    try {
      const { actions, ...rest } = options ?? {};
      const shown = new Notice(title, rest);
      shown.onclick = () => window.focus();
      return Promise.resolve();
    } catch (e) { return Promise.reject(e); }
  } };
  Object.defineProperty(Worker.prototype, "showNotification", { value: showNotification, configurable: true, enumerable: true, writable: true });
})();
