// Getting at the pixels of video frames.

/**
 * RGBA pixels of a `VideoFrame`, or of mediabunny's `VideoSample`, as it is
 * displayed. `into` receives `width * height * 4` bytes.
 */
export async function readPixels(frame, width, height, into) {
  const r = frame.visibleRect;
  const plain = r && r.width === width && r.height === height && !frame.rotation && !frame.flip;
  if (plain && directCopy !== false) {
    try {
      await frame.copyTo(into, { format: 'RGBA', layout: [{ offset: 0, stride: width * 4 }] });
      directCopy = true;
      return;
    } catch (e) {
      if (directCopy) throw e;
      directCopy = false; // Not supported here: draw it instead.
    }
  }
  if (!canvasIsHonest()) throw new Error(TAMPERED);
  if (canvas?.canvas.width !== width || canvas.canvas.height !== height) {
    canvas = context(width, height);
  }
  if (frame.draw) frame.draw(canvas, 0, 0, width, height);
  else canvas.drawImage(frame, 0, 0, width, height);
  into.set(canvas.getImageData(0, 0, width, height).data);
}

let directCopy;
let canvas;
let honest;

export const TAMPERED =
  'このブラウザは、画像の読み取りを妨げる設定（指紋採取の防止など）が有効です。この画面だけ無効にするか、Chrome / Edge を使ってください。';

function context(width, height) {
  return new OffscreenCanvas(width, height).getContext('2d', {
    willReadFrequently: true,
    alpha: false,
  });
}

/**
 * Some browsers return altered pixels from a canvas, to make tracking harder.
 * Text would not be read from them, so nothing would be masked.
 */
export function canvasIsHonest() {
  if (honest === undefined) {
    const c = context(16, 16);
    const image = new ImageData(16, 16);
    for (let i = 0; i < image.data.length; i++) image.data[i] = i % 4 === 3 ? 255 : (i * 37) % 256;
    c.putImageData(image, 0, 0);
    const back = c.getImageData(0, 0, 16, 16).data;
    honest = back.every((v, i) => v === image.data[i]);
  }
  return honest;
}
