// Starts the app. A file of its own, because a strict content security policy forbids scripts inside the page.
// Trunk writes the names of the built files into the tag that loads this.

// An on-screen keyboard covers the lower part of the page without making the page smaller. The app then gets only what
// is in sight, so that the number being typed is not under the keyboard.
const canvas = document.getElementById('app');
const sight = window.visualViewport;
function useWhatIsInSight() {
  if (sight.scale > 1.01) return;
  const covered = document.documentElement.clientHeight - sight.height > 1;
  canvas.style.height = covered ? `${sight.height}px` : '';
  canvas.style.top = covered ? `${sight.offsetTop}px` : '';
}
sight?.addEventListener('resize', useWhatIsInSight);
sight?.addEventListener('scroll', useWhatIsInSight);

const { js, wasm } = document.querySelector('script[data-wasm]').dataset;
try {
  const bindings = await import(new URL(js, document.baseURI).href);
  window.wasmBindings = bindings;
  await bindings.default({ module_or_path: new URL(wasm, document.baseURI).href });
} catch (error) {
  // The app shows its own message when it crashes; this is for a browser or a server that cannot start it.
  const message = document.getElementById('message');
  if (message.hidden) {
    message.textContent = `The app could not start. ${error}`;
    message.hidden = false;
  }
  throw error;
}
