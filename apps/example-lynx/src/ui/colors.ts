/** The same values are in App.css. Icons need them here, because an SVG cannot read the variables of a style. */
export const palettes = {
  light: {
    background: "#f2f2f6",
    card: "#ffffff",
    text: "#1b1b1f",
    secondary: "#5b5c66",
    separator: "#d9d9e0",
    accent: "#0b57c4",
    "on-accent": "#ffffff",
    danger: "#bd2318",
    "on-danger": "#ffffff",
  },
  dark: {
    background: "#0f0f12",
    card: "#1d1d22",
    text: "#f3f3f7",
    secondary: "#a9aab5",
    separator: "#37373f",
    accent: "#83b4ff",
    "on-accent": "#06203f",
    danger: "#ff8a7e",
    "on-danger": "#3b0703",
  },
} as const;

export type Color = keyof (typeof palettes)["light"];
