// The build replaces these imports with the URL of the copied file.

declare module '*.wasm' {
  const url: string;
  export default url;
}

declare module '*.elf' {
  const url: string;
  export default url;
}
