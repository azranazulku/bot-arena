# Playground

The Bot Arena playground, an Angular app that runs matches in the browser. There is no server: the engine is compiled to WebAssembly and runs in a web worker.

The built-in bots are embedded when the app is built. You need everything from the [main README](../README.md#setup) and additionally:

- [Node.js](https://nodejs.org) 24 or later
- the WebAssembly target: `rustup target add wasm32-unknown-unknown`
- the `wasm-bindgen` command, in the version given in `Cargo.lock` (the build prints the install command if it does not match)

```sh
npm ci
npm start        # development server on http://localhost:4200
npm test         # unit tests
npm run build    # production build in dist/
```

Each of these first builds the engine and the built-in bots into `generated/`.

The page has a strict Content Security Policy in `src/index.html`. It does not allow inline styles, so all styles belong in `src/styles.css` instead of in components.
