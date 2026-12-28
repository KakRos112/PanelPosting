/** Layar HP di dalam aplikasi: menampilkan video H.264 dan mengirim ketukan serta tombol. */
const { invoke, Channel } = window.__TAURI__.core;

const KEYS = {
  Enter: 66, Backspace: 67, Delete: 112, Tab: 61, Escape: 4, Home: 122, End: 123, PageUp: 92, PageDown: 93,
  ArrowUp: 19, ArrowDown: 20, ArrowLeft: 21, ArrowRight: 22,
};
export const BUTTONS = { kembali: 4, beranda: 3, terakhir: 187 };
const CTRL = 0x3000;
const CTRL_KEYS = { a: 29, c: 31, x: 52, z: 54 };
const FINGER = -2n;
const RESET_VIDEO = 17;

export function keyMessage(code, meta = 0) {
  const view = new DataView(new ArrayBuffer(28));
  [0, 1].forEach((action) => {
    const at = action * 14;
    view.setUint8(at + 1, action);
    view.setUint32(at + 2, code);
    view.setUint32(at + 10, meta);
  });
  return new Uint8Array(view.buffer);
}

export function textMessage(text) {
  const raw = new TextEncoder().encode(text);
  const out = new Uint8Array(5 + raw.length);
  out[0] = 1;
  new DataView(out.buffer).setUint32(1, raw.length);
  out.set(raw, 5);
  return out;
}

/** action: 0 tekan, 1 lepas, 2 geser */
export function touchMessage(action, { x, y, width, height }) {
  const view = new DataView(new ArrayBuffer(32));
  view.setUint8(0, 2);
  view.setUint8(1, action);
  view.setBigInt64(2, FINGER);
  view.setInt32(10, x);
  view.setInt32(14, y);
  view.setUint16(18, width);
  view.setUint16(20, height);
  view.setUint16(22, action === 1 ? 0 : 0xffff);
  return new Uint8Array(view.buffer);
}

export function scrollMessage({ x, y, width, height }, dx, dy) {
  const view = new DataView(new ArrayBuffer(21));
  const fixed = (n) => Math.max(-0x8000, Math.min(0x7fff, Math.round((n / 16) * 0x8000)));
  view.setUint8(0, 3);
  view.setInt32(1, x);
  view.setInt32(5, y);
  view.setUint16(9, width);
  view.setUint16(11, height);
  view.setInt16(13, fixed(dx));
  view.setInt16(15, fixed(dy));
  return new Uint8Array(view.buffer);
}

/** Nama codec dari SPS, misalnya avc1.42c028. */
export function codecOf(config) {
  for (let i = 0; i + 6 < config.length; i++)
    if (config[i] === 0 && config[i + 1] === 0 && config[i + 2] === 1 && (config[i + 3] & 31) === 7)
      return "avc1." + [...config.slice(i + 4, i + 7)].map((b) => b.toString(16).padStart(2, "0")).join("");
  return null;
}

/** events: { size(width, height), ended(), error(text) } */
export function createMirror(canvas, events) {
  const paint = canvas.getContext("2d", { alpha: false, desynchronized: true });
  let decoder, config, codec, channel;
  let needKey = true;
  let lastReset = 0;

  // Pesan dikirim berurutan. Geseran yang belum terkirim diganti posisi terbaru.
  let queue = [];
  let sending = false;
  async function send(bytes, move = false) {
    if (!channel) return;
    if (move && queue.at(-1)?.move) queue.pop();
    queue.push({ bytes, move });
    if (sending) return;
    sending = true;
    try {
      while (queue.length) {
        const batch = new Uint8Array(queue.reduce((sum, item) => sum + item.bytes.length, 0));
        let at = 0;
        for (const item of queue) {
          batch.set(item.bytes, at);
          at += item.bytes.length;
        }
        queue = [];
        await invoke("mirror_send", batch);
      }
    } catch (error) {
      queue = [];
      if (channel) events.error(String(error));
    } finally {
      sending = false;
    }
  }

  function setup() {
    if (decoder && decoder.state !== "closed") decoder.close();
    needKey = true;
    decoder = new VideoDecoder({
      output: (frame) => {
        if (canvas.width !== frame.displayWidth || canvas.height !== frame.displayHeight) {
          canvas.width = frame.displayWidth;
          canvas.height = frame.displayHeight;
          events.size(canvas.width, canvas.height);
        }
        paint.drawImage(frame, 0, 0);
        frame.close();
      },
      error: recover,
    });
    decoder.configure({ codec, optimizeForLatency: true });
  }

  /** Mulai lagi dari gambar utuh, paling sering sekali per detik. */
  function recover() {
    if (!channel || Date.now() - lastReset < 1000) return;
    lastReset = Date.now();
    setup();
    send(new Uint8Array([RESET_VIDEO]));
  }

  function receive(mine, buffer) {
    if (mine !== channel) return;
    const data = new Uint8Array(buffer);
    if (!data.length) {
      stop();
      return events.ended();
    }
    if (data[0] & 0x80) return; // ukuran layar ikut di dalam gambar
    const body = data.subarray(12);
    if (data[0] & 0x40) {
      config = body.slice();
      codec = codecOf(config);
      return setup();
    }
    const key = Boolean(data[0] & 0x20);
    if (!decoder || decoder.state !== "configured") return recover();
    if (needKey && !key) return;
    let chunk = body;
    if (key) {
      chunk = new Uint8Array(config.length + body.length);
      chunk.set(config);
      chunk.set(body, config.length);
      needKey = false;
    }
    const view = new DataView(buffer);
    const time = (view.getUint32(0) & 0x1fffffff) * 2 ** 32 + view.getUint32(4);
    decoder.decode(new EncodedVideoChunk({ type: key ? "key" : "delta", timestamp: time, data: chunk }));
  }

  async function start(quality) {
    stop();
    const mine = new Channel();
    channel = mine;
    mine.onmessage = (buffer) => {
      try {
        receive(mine, buffer);
      } catch (error) {
        console.error(error);
        recover();
      }
    };
    try {
      await invoke("mirror_start", { frames: mine, quality });
    } catch (error) {
      if (channel === mine) channel = null;
      throw error;
    }
  }

  function stop() {
    channel = null;
    queue = [];
    if (decoder && decoder.state !== "closed") decoder.close();
    decoder = null;
  }

  const position = (event) => {
    const box = canvas.getBoundingClientRect();
    const share = (value, size, pixels) => Math.max(0, Math.min(pixels - 1, Math.round((value / size) * pixels)));
    return {
      x: share(event.clientX - box.left, box.width, canvas.width),
      y: share(event.clientY - box.top, box.height, canvas.height),
      width: canvas.width,
      height: canvas.height,
    };
  };
  let down = false;
  canvas.onpointerdown = (event) => {
    canvas.focus();
    event.preventDefault();
    if (event.button === 2) return send(keyMessage(BUTTONS.kembali));
    if (event.button !== 0) return;
    canvas.setPointerCapture(event.pointerId);
    down = true;
    send(touchMessage(0, position(event)));
  };
  canvas.onpointermove = (event) => down && send(touchMessage(2, position(event)), true);
  canvas.onpointerup = canvas.onpointercancel = (event) => {
    if (!down || event.button > 0) return;
    down = false;
    send(touchMessage(1, position(event)));
  };
  canvas.oncontextmenu = (event) => event.preventDefault();
  canvas.addEventListener(
    "wheel",
    (event) => {
      event.preventDefault();
      send(scrollMessage(position(event), -event.deltaX / 100, -event.deltaY / 100));
    },
    { passive: false },
  );
  canvas.onkeydown = (event) => {
    if (event.altKey || event.metaKey || event.isComposing) return;
    const letter = event.key.toLowerCase();
    if (event.ctrlKey) {
      if (letter === "v") invoke("mirror_paste").catch((error) => events.error(String(error)));
      else if (CTRL_KEYS[letter]) send(keyMessage(CTRL_KEYS[letter], CTRL));
      else return;
    } else if (KEYS[event.key]) send(keyMessage(KEYS[event.key], event.shiftKey ? 0x41 : 0));
    else if (event.key.length === 1) send(textMessage(event.key));
    else return;
    event.preventDefault();
  };

  return { start, stop, press: (name) => send(keyMessage(BUTTONS[name])) };
}
