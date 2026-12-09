// Thin adapter preserving the established hero.html message contract on Tauri 2.
(function () {
  const invoke = window.__TAURI__?.core?.invoke;

  let pendingHeroPayload = null;

  function deliverHero(payload) {
    if (typeof window.updateHero === "function") {
      window.updateHero(payload);
    }
    const frame = document.getElementById("heroFrame");
    if (frame && frame.contentWindow && typeof frame.contentWindow.updateHero === "function") {
      frame.contentWindow.updateHero(payload);
      return true;
    }
    return false;
  }

  window.addEventListener("DOMContentLoaded", () => {
    const frame = document.getElementById("heroFrame");
    if (frame) {
      frame.addEventListener("load", () => {
        if (pendingHeroPayload) deliverHero(pendingHeroPayload);
      });
    }
  });

  window.RadialBridge = {
    convertFileSrc(path) {
      return window.__TAURI__?.core?.convertFileSrc?.(path) || path;
    },
    updateHero(payload) {
      pendingHeroPayload = payload;
      deliverHero(payload);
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
