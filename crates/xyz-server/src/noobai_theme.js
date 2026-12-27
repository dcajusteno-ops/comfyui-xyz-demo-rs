(function () {
  if (window.__noobaiThemeBridge) return;
  window.__noobaiThemeBridge = true;
  var html = document.documentElement;

  function readInitial() {
    var match = /[?&]theme=(light|dark)/.exec(location.search);
    return match ? match[1] : 'dark';
  }
  function apply(theme) {
    var value = theme === 'light' ? 'light' : 'dark';
    html.dataset.theme = value;
    html.style.colorScheme = value;
  }
  function applyWallpaper(config) {
    if (!config || !config.enabled || !config.url) {
      html.dataset.comfyWallpaper = 'off';
      ['--comfy-wp-image', '--comfy-wp-fit', '--comfy-wp-dim', '--comfy-wp-blur'].forEach(function (name) {
        html.style.removeProperty(name);
      });
      return;
    }
    html.dataset.comfyWallpaper = 'on';
    html.style.setProperty('--comfy-wp-image', 'url("' + config.url + '")');
    html.style.setProperty('--comfy-wp-fit', config.fit === 'contain' ? 'contain' : 'cover');
    html.style.setProperty('--comfy-wp-dim', String(Math.max(0, Math.min(1, Number(config.dim) || 0))));
    html.style.setProperty('--comfy-wp-blur', config.blur ? '12px' : '0px');
  }
  function ack(token) {
    requestAnimationFrame(function () {
      requestAnimationFrame(function () {
        try {
          window.parent.postMessage({ type: 'comfy-theme-applied', token: token }, '*');
        } catch (error) { /* 忽略 */ }
        setTimeout(function () { html.classList.remove('comfy-theme-snapshot'); }, 120);
      });
    });
  }

  apply(readInitial());

  window.addEventListener('message', function (event) {
    var data = event.data;
    if (!data) return;
    if (data.type === 'comfy-theme') {
      if (data.token) html.classList.add('comfy-theme-snapshot');
      apply(data.theme);
      if (data.token) ack(data.token);
    }
    if (data.type === 'comfy-wallpaper') applyWallpaper(data.config);
  });
})();