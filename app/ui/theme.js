// Applies the saved theme before the page paints, so a dark window never flashes white.
// "auto" follows the system setting and keeps following it while the app is open.
(function () {
  const media = matchMedia("(prefers-color-scheme: dark)");
  window.cvbTheme = {
    get: () => localStorage.getItem("cvb-theme") || "auto",
    set(choice) { localStorage.setItem("cvb-theme", choice); this.apply(); },
    apply() {
      const choice = this.get();
      const dark = choice === "dark" || (choice === "auto" && media.matches);
      document.documentElement.dataset.theme = dark ? "dark" : "light";
      // On a Mac the window's appearance sets the sidebar material, so it follows the choice.
      if (/Mac/.test(navigator.platform) && window.__TAURI__) {
        window.__TAURI__.window.getCurrentWindow().setTheme(choice === "auto" ? null : choice).catch(() => {});
      }
    },
  };
  media.addEventListener("change", () => window.cvbTheme.apply());
  window.cvbTheme.apply();
})();
