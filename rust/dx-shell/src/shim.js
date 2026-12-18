(function () {
  // Compatibility shim: the page keeps talking to window.pywebview.api, the
  // shell forwards each call over the wry IPC channel and answers through
  // window.__dxResolve(id, response).  Only ASCII identifiers are used here.
  // Early marker so the page's adaptNativeHost() can hide the drawn caption
  // buttons before first paint (the DOMContentLoaded class below repeats it).
  window.__dxNativeHost = true;
  var seq = 0;
  var pending = {};
  function call(method, args) {
    return new Promise(function (resolve, reject) {
      var id = ++seq;
      pending[id] = { resolve: resolve, reject: reject };
      try {
        window.ipc.postMessage(JSON.stringify({ id: id, method: method, args: args }));
      } catch (e) {
        delete pending[id];
        reject(e);
      }
    });
  }
  var api = {};
  ['snapshot', 'logs', 'act', 'drag', 'win', 'theme_frame'].forEach(function (name) {
    api[name] = function () {
      return call(name, Array.prototype.slice.call(arguments));
    };
  });
  window.pywebview = { api: api };
  window.__dxResolve = function (id, resp) {
    var p = pending[id];
    if (!p) return;
    delete pending[id];
    if (resp && resp.ok) {
      p.resolve(resp.result);
    } else {
      p.reject(new Error((resp && (resp.message || resp.code)) || 'bridge error'));
    }
  };
  window.addEventListener('error', function (e) {
    try {
      window.ipc.postMessage(JSON.stringify({ id: 0, method: '__jserror', args: [String(e.message) + ' @' + e.filename + ':' + e.lineno] }));
    } catch (_) {}
  });
  // Host-triggered close question.  The page's askClose() box is a singleton
  // that can only be dismissed by the user (Cancel removes the card without
  // telling the host).  Watch the card and report its removal so the shell
  // can go back to Idle and ask again on the next X instead of hiding the
  // window on a stale timeout.
  var askObs = null;
  window.__dxAskHost = function () {
    if (typeof window.askClose !== 'function') return false;
    try { window.askClose(); } catch (e) { return false; }
    var card = null;
    var mods = document.querySelectorAll('.modal');
    for (var i = 0; i < mods.length; i++) {
      var m = mods[i];
      if (m.querySelector('.acts') && m.querySelector('.chk.opt')) card = m;
    }
    if (!card) return true;
    if (askObs) { askObs.disconnect(); askObs = null; }
    askObs = new MutationObserver(function () {
      if (card.isConnected) return;
      if (askObs) { askObs.disconnect(); askObs = null; }
      try { window.ipc.postMessage(JSON.stringify({ id: 0, method: 'askcancel', args: [] })); } catch (_) {}
    });
    askObs.observe(document.body, { childList: true });
    return true;
  };
  function ready() {
    try { document.body.classList.add('native-titlebar'); } catch (_) {}
    setTimeout(function () { window.dispatchEvent(new Event('pywebviewready')); }, 60);
  }
  if (document.readyState === 'complete') ready();
  else window.addEventListener('load', ready);
})();
