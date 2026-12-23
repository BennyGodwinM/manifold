// Theme toggle and mobile navigation. The site is complete without this file.
(function () {
  "use strict";
  var root = document.documentElement;
  var key = "manifold-theme";
  root.classList.add("js");
  try {
    if (localStorage.getItem(key) === "light") root.setAttribute("data-theme", "light");
  } catch (e) { /* storage blocked: keep the dark default */ }

  document.addEventListener("DOMContentLoaded", function () {
    var theme = document.getElementById("theme-button");
    var menu = document.getElementById("nav-button");
    var nav = document.getElementById("site-nav");
    if (theme) {
      theme.hidden = false;
      theme.addEventListener("click", function () {
        var light = root.getAttribute("data-theme") !== "light";
        if (light) root.setAttribute("data-theme", "light");
        else root.removeAttribute("data-theme");
        try { localStorage.setItem(key, light ? "light" : "dark"); } catch (e) { /* not remembered */ }
      });
    }
    if (menu && nav) {
      menu.hidden = false;
      menu.addEventListener("click", function () {
        var open = nav.classList.toggle("open");
        menu.setAttribute("aria-expanded", open ? "true" : "false");
      });
    }
  });
})();
