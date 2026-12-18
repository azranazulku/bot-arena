/// <reference lib="webworker" />

// Runs matches outside the page's main thread, so a slow or malicious bot cannot freeze
// the page. The page stops the worker if a match takes too long.

import init, * as engine from '../../../generated/engine/arena_wasm';
import { handleRequest } from './handle-request';
import { WorkerMessage, WorkerRequest } from './protocol';

addEventListener('message', async ({ data }: MessageEvent<WorkerRequest>) => {
  const post = (message: WorkerMessage) => postMessage(message);
  try {
    await init({ module_or_path: data.wasmUrl });
  } catch {
    post({ kind: 'failed', reason: 'the engine could not be loaded' });
    return;
  }
  handleRequest(engine, data, post);
});
