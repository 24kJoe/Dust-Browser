// Runs in Chrome's store: its own "Add to Chrome" button tells Dust, which checks the page by itself and asks first.
(() => {
  if (window.dustAdds) return;
  window.dustAdds = true;
  addEventListener("click", e => {
    const button = e.target instanceof Element && e.target.closest("button");
    if (!e.isTrusted || !button || !location.pathname.includes("/detail/") || !/chrome/i.test(button.innerText)) return;
    e.preventDefault();
    e.stopImmediatePropagation();
    location.href = "dust-add:";
  }, true);
})();
