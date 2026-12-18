# Web app

An Angular app that runs matches in the browser: the engine is compiled to WebAssembly and runs in a web worker. It is built in two versions:

- The **playground** needs no server and is published on GitHub Pages. This is the default.
- The **full version** adds login, uploads, the ladder and the matches on the server (`src/app/server/`). The build `--configuration production,server` replaces `src/app/app.ts`, so the playground contains none of it. The [Dockerfile](../Dockerfile) uses it; see [Running the full version locally](../README.md#running-the-full-version-locally).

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

The page has a strict Content Security Policy in `src/index.html`; the server sends its own as a header. It does not allow inline styles, so all styles belong in `src/styles.css` instead of in components.
