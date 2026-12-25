// Reads and writes video files with WebCodecs (through mediabunny).
//
// Frames keep the times they have in the input, so nothing is dropped or
// doubled when the frame rate varies, as it does in screen recordings. A
// frame is known by its number, counted from 0.

import {
  ALL_FORMATS,
  AudioSampleSink,
  AudioSampleSource,
  BlobSource,
  BufferSource,
  BufferTarget,
  EncodedAudioPacketSource,
  EncodedPacketSink,
  Input,
  Mp4OutputFormat,
  Output,
  Quality,
  VideoSample,
  VideoSampleSink,
  VideoSampleSource,
  WebMOutputFormat,
  canEncodeAudio,
  canEncodeVideo,
} from '../vendor/mediabunny-1.66.8/mediabunny.min.mjs';
import { readPixels } from './pixels.js';
import { answer, reply } from './rpc.js';
import { serve } from './sync.js';

/** Open videos by id. */
const videos = new Map();
/** The job of the engine: the video it reads and the one it writes. */
let job = null;

answer({
  async open({ id, file }) {
    const video = await Video.open(new BlobSource(file));
    videos.set(id, video);
    return video.info;
  },
  close({ id }) {
    videos.get(id)?.close();
    videos.delete(id);
  },
  /** One frame for the editor, as RGBA. */
  async frame({ id, n }) {
    const video = videos.get(id);
    const { width, height } = video.info;
    const sample = await video.sink.getSample(video.times[n]);
    if (!sample) throw new Error('このフレームは読み取れません');
    const rgba = new Uint8ClampedArray(width * height * 4);
    try {
      await readPixels(sample, width, height, rgba);
    } finally {
      sample.close();
    }
    return reply({ rgba, width, height }, [rgba.buffer]);
  },
  /** Get ready for a job on an open video. Answers the engine at `port`. */
  async startJob({ id, port }) {
    await endJob();
    job = new Job(videos.get(id));
    serve(port, {
      encoder: () => job.encoder(),
      openReader: ({ output }) => job.openReader(output),
      readFrame: (_, data) => job.readFrame(new Uint8Array(data)),
      openWriter: ({ keepAudio }) => job.openWriter(keepAudio),
      writeFrame: (_, data, bytes) => job.writeFrame(new Uint8Array(data, 0, bytes)),
      closeWriter: () => job.closeWriter(),
    });
  },
  /** Returns the finished file, if there is one. */
  async endJob() {
    const file = job?.output && new Blob([job.output], { type: job.mime });
    const extension = job?.extension;
    await endJob();
    return file ? { file, extension } : null;
  },
});

async function endJob() {
  const old = job;
  job = null;
  await old?.dispose();
}

class Video {
  static async open(source) {
    const v = new Video();
    v.input = new Input({ source, formats: ALL_FORMATS });
    if (!(await v.input.canRead())) throw new Error('対応していない動画の形式です');
    v.track = await v.input.getPrimaryVideoTrack();
    if (!v.track) throw new Error('映像がありません');
    v.codec = await v.track.getCodec();
    if (!(await v.track.canDecode())) {
      throw new Error(`このブラウザは、この動画の形式 (${v.codec ?? '不明'}) を再生できません`);
    }
    v.audio = await v.input.getPrimaryAudioTrack();
    v.sink = new VideoSampleSink(v.track);
    v.times = [];
    let end = 0;
    const packets = new EncodedPacketSink(v.track).packets(undefined, undefined, {
      metadataOnly: true,
    });
    for await (const p of packets) {
      v.times.push(p.timestamp);
      end = Math.max(end, p.timestamp + p.duration);
    }
    if (!v.times.length) throw new Error('映像がありません');
    v.times.sort((a, b) => a - b);
    // What is before 0 is not shown by players.
    const shown = v.times.findIndex((t) => t >= 0);
    if (shown > 0) v.times.splice(0, shown);
    v.end = Math.max(end, v.times.at(-1) + 1e-3);
    const seconds = v.end - v.times[0];
    v.info = {
      width: await v.track.getDisplayWidth(),
      height: await v.track.getDisplayHeight(),
      frames: v.times.length,
      seconds,
      fps: v.times.length / seconds,
      times: v.times.map((t) => t - v.times[0]),
      codec: v.codec,
      audio: v.audio ? ((await v.audio.getCodec()) ?? 'unknown') : null,
    };
    return v;
  }

  close() {
    this.input.dispose();
  }
}

/** Frames decoded ahead of the engine. */
const AHEAD = 3;

/** Decodes a video from the start, a few frames ahead. */
class Reader {
  constructor(video) {
    const { width, height } = video.info;
    this.size = { width, height };
    this.samples = video.sink.samplesAtTimestamps(video.times);
    this.free = Array.from({ length: AHEAD }, () => new Uint8Array(width * height * 4));
    this.ready = [];
    this.fill();
  }

  fill() {
    while (this.free.length) {
      const pixels = this.free.pop();
      const before = this.ready.at(-1) ?? this.last;
      const next = this.decode(pixels, before);
      next.catch(() => {}); // Reported by `next`.
      this.ready.push(next);
    }
  }

  async decode(pixels, before) {
    await before;
    const { value: sample, done } = await this.samples.next();
    if (done) return null;
    // A frame that is missing must not go unnoticed.
    if (!sample) throw new Error('動画に読み取れないフレームがあります');
    try {
      await readPixels(sample, this.size.width, this.size.height, pixels);
    } finally {
      sample.close();
    }
    return pixels;
  }

  /** False at the end. */
  async next(into) {
    this.last = this.ready.shift();
    const pixels = await this.last;
    if (!pixels) return false;
    into.set(pixels);
    this.free.push(pixels);
    this.fill();
    return true;
  }

  async close() {
    await Promise.allSettled(this.ready);
    await this.samples.return();
  }
}

class Job {
  constructor(video) {
    this.video = video;
    this.output = null;
  }

  /** Choose how to encode. MP4 (H.264) plays everywhere; not every browser can write it. */
  async encoder() {
    const { width, height } = this.video.info;
    const quality = new Quality('high');
    const even = (n) => n + (n % 2);
    const choices = [
      { codec: 'avc', mp4: true, width: even(width), height: even(height) },
      { codec: 'vp9', mp4: false, width, height },
      { codec: 'vp8', mp4: false, width, height },
      { codec: 'av1', mp4: true, width: even(width), height: even(height) },
    ];
    for (const c of choices) {
      const size = { width: c.width, height: c.height };
      if (await canEncodeVideo(c.codec, { ...size, quality })) {
        this.choice = { ...c, quality };
        this.extension = c.mp4 ? 'mp4' : 'webm';
        this.mime = c.mp4 ? 'video/mp4' : 'video/webm';
        return `WebCodecs ${c.codec}`;
      }
    }
    throw new Error('このブラウザは、この大きさの動画を書き出せません');
  }

  async openReader(output) {
    await this.reader?.close();
    let video = this.video;
    if (output) {
      this.check?.close();
      video = this.check = await Video.open(new BufferSource(this.output));
      if (video.info.frames !== this.video.info.frames) {
        throw new Error(`書き出した動画のフレーム数が違います (${video.info.frames})`);
      }
    }
    this.reader = new Reader(video);
    return this.reader.size;
  }

  readFrame(data) {
    const { width, height } = this.reader.size;
    return this.reader.next(data.subarray(0, width * height * 4));
  }

  async openWriter(keepAudio) {
    await this.writer?.cancel();
    this.output = null;
    this.writer = new Writer(this.video, this.choice);
    await this.writer.start(keepAudio);
  }

  async writeFrame(rgba) {
    await this.writer.add(rgba);
  }

  async closeWriter() {
    this.output = await this.writer.finish();
    this.writer = null;
  }

  async dispose() {
    await this.reader?.close().catch(() => {});
    await this.writer?.cancel().catch(() => {});
    this.check?.close();
  }
}

/** Audio is written this far ahead of the picture. */
const AUDIO_LEAD = 1;

class Writer {
  constructor(video, choice) {
    this.video = video;
    this.choice = choice;
    this.n = 0;
    this.adding = Promise.resolve();
  }

  async start(keepAudio) {
    const { codec, quality, mp4 } = this.choice;
    this.target = new BufferTarget();
    // Nothing is copied from the input but pixels and sound: no titles,
    // places or dates.
    this.out = new Output({
      format: mp4 ? new Mp4OutputFormat({ fastStart: 'in-memory' }) : new WebMOutputFormat(),
      target: this.target,
    });
    this.source = new VideoSampleSource({ codec, quality, latencyMode: 'quality' });
    this.out.addVideoTrack(this.source);
    if (keepAudio && this.video.audio) this.audio = await this.openAudio();
    await this.out.start();
  }

  /** Copy the sound as it is if every player can read it in the new file. */
  async openAudio() {
    const track = this.video.audio;
    const codec = await track.getCodec();
    if ((this.choice.mp4 ? ['aac', 'mp3'] : ['opus', 'vorbis']).includes(codec)) {
      return this.copyAudio(track, codec);
    }
    const decodable = await track.canDecode();
    if (decodable) {
      const { numberOfChannels, sampleRate } = await track.getDecoderConfig();
      const quality = new Quality('high');
      // Chrome on Linux cannot write AAC. Most players also read Opus in MP4.
      for (const wanted of this.choice.mp4 ? ['aac', 'opus'] : ['opus']) {
        if (wanted === codec) break;
        if (await canEncodeAudio(wanted, { numberOfChannels, sampleRate, quality })) {
          return this.encodeAudio(track, wanted, quality);
        }
      }
    }
    if (codec === 'opus') return this.copyAudio(track, codec);
    throw new Error(
      `このブラウザは、この動画の音声 (${codec ?? '不明'}) を${decodable ? '書き出せ' : '読み取れ'}ません。「音声を残す」を外してください`,
    );
  }

  async copyAudio(track, codec) {
    const start = this.video.times[0];
    const source = new EncodedAudioPacketSource(codec);
    this.out.addAudioTrack(source);
    const meta = { decoderConfig: await track.getDecoderConfig() };
    const packets = new EncodedPacketSink(track).packets();
    return pump(source, packets, (p) => {
      const timestamp = p.timestamp - start;
      return [timestamp, () => source.add(p.clone({ timestamp }), meta)];
    });
  }

  encodeAudio(track, codec, quality) {
    const start = this.video.times[0];
    const source = new AudioSampleSource({ codec, quality });
    this.out.addAudioTrack(source);
    return pump(source, new AudioSampleSink(track).samples(), (s) => {
      const timestamp = s.timestamp - start;
      return [
        timestamp,
        async () => {
          s.setTimestamp(timestamp);
          await source.add(s);
          s.close();
        },
        () => s.close(),
      ];
    });
  }

  /** Returns before the frame is encoded; the next call waits for it. */
  async add(rgba) {
    await this.adding;
    const { times, end, info } = this.video;
    const n = this.n++;
    if (n >= times.length) throw new Error('too many frames');
    const timestamp = times[n] - times[0];
    const duration = (times[n + 1] ?? end) - times[n];
    const { width, height } = this.choice;
    const data = extended(rgba, info.width, info.height, width, height);
    const sample = new VideoSample(data, {
      format: 'RGBA',
      codedWidth: width,
      codedHeight: height,
      timestamp,
      duration,
    });
    this.adding = (async () => {
      try {
        await this.source.add(sample);
        await this.audio?.until(timestamp + AUDIO_LEAD);
      } finally {
        sample.close();
      }
    })();
    this.adding.catch(() => {}); // Reported by the next call.
  }

  async finish() {
    await this.adding;
    if (this.n !== this.video.times.length) throw new Error('frames are missing');
    this.source.close();
    await this.audio?.until(this.video.end - this.video.times[0]);
    await this.out.finalize();
    return this.target.buffer;
  }

  async cancel() {
    await this.adding.catch(() => {});
    await this.out.cancel();
  }
}

/** Hands sound over piece by piece, together with the picture. */
function pump(source, pieces, prepare) {
  let next = null;
  let done = false;
  return {
    async until(time) {
      while (!done) {
        next ??= await pieces.next();
        if (next.done) {
          done = true;
          source.close();
          return;
        }
        const [timestamp, add, drop] = prepare(next.value);
        if (timestamp > time) return;
        next = null;
        if (timestamp >= 0) await add();
        else drop?.();
      }
    },
  };
}

/** A copy with the last row and column repeated where the size grows. */
function extended(rgba, w, h, toW, toH) {
  if (w === toW && h === toH) return rgba.slice();
  const from = new Uint32Array(rgba.slice().buffer);
  const to = new Uint32Array(toW * toH);
  for (let y = 0; y < toH; y++) {
    const row = Math.min(y, h - 1) * w;
    to.set(from.subarray(row, row + w), y * toW);
    to.fill(from[row + w - 1], y * toW + w, (y + 1) * toW);
  }
  return new Uint8Array(to.buffer);
}
