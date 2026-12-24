// iOS-style pop-up menus for the settings window.
// Each native <select> stays in the DOM as the source of truth (settings.ts keeps
// reading .value and listening for "change"); it is hidden and driven by a button
// that opens a glass menu with a checkmark on the current option.

const CHEVRONS =
  '<svg viewBox="0 0 12 12" aria-hidden="true"><path d="M3.5 4.75 6 2.25l2.5 2.5M3.5 7.25 6 9.75l2.5-2.5"/></svg>';
const CHECK = '<svg viewBox="0 0 12 12" aria-hidden="true"><path d="M2.5 6.4 4.9 8.7 9.5 3.4"/></svg>';

let openMenu: { menu: HTMLElement; button: HTMLButtonElement; close: () => void } | null = null;

export function enhanceSelects(root: ParentNode = document) {
  root.querySelectorAll<HTMLSelectElement>("select:not([data-ios])").forEach(enhance);
}

function enhance(select: HTMLSelectElement) {
  select.dataset.ios = "1";
  const button = document.createElement("button");
  button.type = "button";
  button.className = "ios-select" + (select.classList.contains("w-full") ? " w-full" : "");
  button.setAttribute("aria-haspopup", "listbox");
  if (select.title) button.title = select.title;
  const label = document.createElement("span");
  label.className = "ios-select-label";
  button.append(label);
  button.insertAdjacentHTML("beforeend", CHEVRONS);
  select.after(button);
  select.classList.add("ios-select-native");

  const sync = () => {
    label.textContent = select.selectedOptions[0]?.textContent ?? "";
    button.disabled = select.disabled;
  };
  // settings.ts assigns .value / .disabled directly, which fires no event:
  // wrap the instance setters so the button follows programmatic changes too.
  for (const prop of ["value", "disabled", "selectedIndex"] as const) {
    const desc =
      Object.getOwnPropertyDescriptor(HTMLSelectElement.prototype, prop) ??
      Object.getOwnPropertyDescriptor(HTMLElement.prototype, prop);
    if (!desc?.set || !desc.get) continue;
    Object.defineProperty(select, prop, {
      configurable: true,
      get() {
        return desc.get!.call(this);
      },
      set(v) {
        desc.set!.call(this, v);
        sync();
      },
    });
  }
  new MutationObserver(sync).observe(select, { childList: true, subtree: true, attributes: true });
  select.addEventListener("change", sync);
  sync();

  button.addEventListener("click", (e) => {
    e.stopPropagation();
    if (openMenu?.button === button) return openMenu.close();
    openMenu?.close();
    showMenu(select, button);
  });
}

function showMenu(select: HTMLSelectElement, button: HTMLButtonElement) {
  const menu = document.createElement("div");
  menu.className = "ios-menu";
  menu.setAttribute("role", "listbox");
  const items: HTMLButtonElement[] = [];
  Array.from(select.options).forEach((opt, i) => {
    const item = document.createElement("button");
    item.type = "button";
    item.className = "ios-menu-item";
    item.setAttribute("role", "option");
    item.disabled = opt.disabled;
    const selected = i === select.selectedIndex;
    item.setAttribute("aria-selected", String(selected));
    const check = document.createElement("span");
    check.className = "ios-menu-check";
    if (selected) check.innerHTML = CHECK;
    const text = document.createElement("span");
    text.textContent = opt.textContent ?? "";
    item.append(check, text);
    item.addEventListener("click", (e) => {
      e.stopPropagation();
      if (select.selectedIndex !== i) {
        select.selectedIndex = i;
        select.dispatchEvent(new Event("change", { bubbles: true }));
      }
      close();
      button.focus();
    });
    items.push(item);
    menu.append(item);
  });
  document.body.append(menu);

  // Place under the button (above when there is no room), at least as wide.
  const r = button.getBoundingClientRect();
  menu.style.minWidth = `${Math.max(r.width, 180)}px`;
  const h = menu.offsetHeight;
  const below = r.bottom + 6 + h <= window.innerHeight - 8;
  const top = below ? r.bottom + 6 : Math.max(8, r.top - 6 - h);
  const left = Math.min(r.left, window.innerWidth - menu.offsetWidth - 8);
  menu.style.top = `${top}px`;
  menu.style.left = `${Math.max(8, left)}px`;
  menu.style.transformOrigin = below ? "top center" : "bottom center";
  requestAnimationFrame(() => menu.classList.add("open"));

  let focusIndex = Math.max(0, select.selectedIndex);
  items[focusIndex]?.focus();
  const onKey = (e: KeyboardEvent) => {
    if (e.key === "Escape") {
      e.preventDefault();
      close();
      button.focus();
    } else if (e.key === "ArrowDown" || e.key === "ArrowUp") {
      e.preventDefault();
      const step = e.key === "ArrowDown" ? 1 : -1;
      focusIndex = (focusIndex + step + items.length) % items.length;
      items[focusIndex]?.focus();
    } else if (e.key === "Tab") {
      close();
    }
  };
  const onOutside = (e: MouseEvent) => {
    if (!menu.contains(e.target as Node)) close();
  };
  function close() {
    document.removeEventListener("keydown", onKey, true);
    document.removeEventListener("mousedown", onOutside, true);
    window.removeEventListener("blur", close);
    window.removeEventListener("resize", close);
    menu.classList.remove("open");
    menu.style.pointerEvents = "none";
    setTimeout(() => menu.remove(), 140); // let the fade finish
    button.classList.remove("open");
    if (openMenu?.menu === menu) openMenu = null;
  }
  document.addEventListener("keydown", onKey, true);
  document.addEventListener("mousedown", onOutside, true);
  window.addEventListener("blur", close);
  window.addEventListener("resize", close);
  button.classList.add("open");
  openMenu = { menu, button, close };
}
