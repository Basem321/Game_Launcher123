// Thin adapter preserving the C# <-> hero.html message contract on Tauri 2.
(function () {
  const invoke = window.__TAURI__?.core?.invoke;

  window.RadialBridge = {
    convertFileSrc(path) {
      return window.__TAURI__?.core?.convertFileSrc?.(path) || path;
    },
    updateHero(payload) {
      if (typeof window.updateHero === "function") {
        window.updateHero(payload);
      }
      const frame = document.getElementById("heroFrame");
      if (frame && frame.contentWindow && typeof frame.contentWindow.updateHero === "function") {
        frame.contentWindow.updateHero(payload);
      }
    },
    stopVideo() {
      if (typeof window.stopVideo === "function") {
        window.stopVideo();
      }
      const frame = document.getElementById("heroFrame");
      if (frame && frame.contentWindow && typeof frame.contentWindow.stopVideo === "function") {
        frame.contentWindow.stopVideo();
      }
    },
    async invoke(cmd, args) {
      if (!invoke) return null;
      return invoke(cmd, args || {});
    }
  };

  window.addEventListener("message", (event) => {
    const data = event.data;
    if (data && data.type === "fullscreen" && typeof data.value === "boolean") {
      document.body.classList.toggle("video-fullscreen", data.value);
    }
  });
})();
