// Runs in a worker: browsers stop the animation frames of a page in the background, and slow down its timers, but
// not the timers of its workers. The page uses these ticks to keep the simulation going while it is not drawn.
setInterval(() => postMessage(null), 1000 / 60);

export {};
