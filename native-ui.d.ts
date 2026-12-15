declare namespace JSX {
  interface IntrinsicElements {
    Column: { children?: any };
    Row: { children?: any };
    Text: { children?: string | number | any };
    Button: { children?: string | number | any; onClick?: () => void };
  }
}