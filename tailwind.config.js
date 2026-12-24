import containerQueries from "@tailwindcss/container-queries";
import forms from "@tailwindcss/forms";

/** @type {import('tailwindcss').Config} */
export default {
  content: ["./settings.html", "./src/**/*.ts"],
  darkMode: "class",
  theme: {
    extend: {
      colors: {
        "primary": "#409CFF",
        "on-primary": "#FFFFFF",
        "primary-container": "#0071E3",
        "on-primary-container": "#FFFFFF",
        "secondary": "#8E8E93",
        "secondary-container": "rgba(255,255,255,0.08)",
        "surface": "rgba(18,19,24,0.22)",
        "surface-variant": "rgba(255,255,255,0.08)",
        "surface-container": "rgba(255,255,255,0.07)",
        "surface-container-low": "rgba(255,255,255,0.04)",
        "surface-container-high": "rgba(255,255,255,0.10)",
        "surface-container-highest": "rgba(255,255,255,0.13)",
        "surface-bright": "rgba(255,255,255,0.10)",
        "on-surface": "#F2F2F7",
        "on-surface-variant": "rgba(235,235,245,0.64)",
        "outline": "rgba(235,235,245,0.30)",
        "outline-variant": "rgba(255,255,255,0.12)",
        "error": "#FF453A",
        "background": "rgba(18,19,24,0.22)",
        "on-background": "#F2F2F7",
        "inverse-primary": "#0071E3",
        "tertiary": "#AEAEB2",
        "success": "#30D158",
      },
      fontFamily: {
        "sans": ["Geist Variable", "sans-serif"],
        "mono": ["JetBrains Mono", "monospace"],
      },
      fontSize: {
        "2xs": ["11px", { lineHeight: "16px" }],
      }
    }
  },
  plugins: [forms, containerQueries],
};
