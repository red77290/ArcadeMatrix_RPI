pubFn();

function pubFn() {
  window.showToast = function(message, type = 'info', opts = null) {
    const container = document.getElementById('toast-container');
    if (!container) return;

    const toast = document.createElement('div');
    toast.className = `toast toast-${type}`;
    toast.textContent = message;
    if (opts && typeof opts.onClick === 'function') {
      toast.style.cursor = 'pointer';
      toast.style.borderColor = 'var(--accent)';
      toast.addEventListener('click', () => {
        toast.remove();
        opts.onClick();
      });
    }

    container.appendChild(toast);

    setTimeout(() => {
      toast.remove();
    }, (opts && opts.duration) || 3500);
  };
}
