// The URL fragment stays in this document. Send it only to this origin.
const key = location.hash.slice(1);
const canvas = document.querySelector('canvas');
const context = canvas.getContext('2d');
let last = '';

function clear() {
  context.clearRect(0, 0, canvas.width, canvas.height);
  last = '';
}

async function receive() {
  let retry = 0;
  try {
    const response = await fetch('/frame', {
      headers: { 'x-source-key': key, 'x-last-frame': last },
      cache: 'no-store',
      credentials: 'omit',
      mode: 'same-origin',
      redirect: 'error',
      signal: AbortSignal.timeout(1500),
    });
    if (response.status === 204) {
      clear();
      retry = 125;
    } else if (response.status === 200) {
      const image = await createImageBitmap(await response.blob());
      context.drawImage(image, 0, 0, canvas.width, canvas.height);
      image.close();
      last = response.headers.get('x-frame');
    } else if (response.status !== 304) {
      clear();
      retry = 1000;
    }
  } catch {
    clear();
    retry = 500;
  }
  setTimeout(receive, retry);
}

if (/^[A-Za-z0-9_-]{32}$/.test(key)) void receive();
