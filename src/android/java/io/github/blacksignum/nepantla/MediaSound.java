// Copyright © 2026 Goulielmos (for the Anhaven Project)
// SPDX-License-Identifier: GPL-3.0-only

package io.github.blacksignum.nepantla;

import android.Manifest;
import android.app.Activity;
import android.app.Application;
import android.content.Context;
import android.content.pm.PackageManager;
import android.media.AudioAttributes;
import android.media.AudioDeviceInfo;
import android.media.AudioFocusRequest;
import android.media.AudioFormat;
import android.media.AudioManager;
import android.media.AudioRecord;
import android.media.AudioTimestamp;
import android.media.AudioTrack;
import android.media.MediaRecorder;
import android.os.Bundle;
import android.os.Process;
import android.os.SystemClock;
import android.util.Log;
import java.nio.ByteBuffer;
import java.nio.ByteOrder;
import java.util.concurrent.atomic.AtomicInteger;

final class MediaSound {
    private static final int MIN_RATE = 8000, MAX_RATE = 192000, ROOM = 1 << 16, PAUSE = -2; // PCM_PAUSE
    private static final int LASTS_MS = 5000, QUIET_MS = 1000, IDLE_MS = 200, TICK_MS = 5;
    // The audio process abandons an output after 500 ms without playback progress.
    private static final int STUCK_MS = 300;
    private static final int AUDIBLE = 32; // Ignore samples below this amplitude on the 16-bit PCM scale.
    private static final float DUCKED = 0.2f;

    private static int calls, modeBefore;
    private static boolean switched, routed; // Track routing changes made here so we can undo them.
    private static volatile boolean talking;

    private static AudioFocusRequest focus; // made once
    private static long heardSince, heardLast, lastFocusRequestMs;
    private static boolean refused;
    // Track outstanding focus requests and whether the next audible buffer should trigger a retry. A volume of zero
    // indicates lost or denied focus.
    private static volatile boolean focused, again;
    private static volatile float volume = 1;
    private static final AtomicInteger losses = new AtomicInteger(); // Each loss triggers a pause.

    private MediaSound() {}

    static void list(Application app, StringBuilder out) {
        AudioManager audio = (AudioManager) app.getSystemService(Context.AUDIO_SERVICE);
        if (audio.getDevices(AudioManager.GET_DEVICES_INPUTS).length > 0) out.append("microphone\tdefault\t48000\n");
        out.append("speaker\tdefault\n");
    }

    private static boolean valid(int rate, int channels) {
        return rate >= MIN_RATE && rate <= MAX_RATE && (channels == 1 || channels == 2);
    }

    static int microphone(Application app, int rate, int channels) {
        if (app.checkSelfPermission(Manifest.permission.RECORD_AUDIO) != PackageManager.PERMISSION_GRANTED)
            return -Media.NO_PERMISSION;
        if (!valid(rate, channels)) return -Media.FAILED;
        int mask = channels == 1 ? AudioFormat.CHANNEL_IN_MONO : AudioFormat.CHANNEL_IN_STEREO;
        int least = AudioRecord.getMinBufferSize(rate, mask, AudioFormat.ENCODING_PCM_16BIT);
        if (least <= 0) return -Media.FAILED;
        AudioRecord record = new AudioRecord(MediaRecorder.AudioSource.VOICE_COMMUNICATION, rate, mask,
                AudioFormat.ENCODING_PCM_16BIT, Math.max(least, rate / 100 * channels * 2 * 4));
        Microphone m = null;
        boolean opened = false;
        try {
            if (record.getState() != AudioRecord.STATE_INITIALIZED) return -Media.FAILED;
            m = new Microphone(app, record, rate, channels);
            if (!m.connect()) return -Media.FAILED;
            m.call();
            record.startRecording();
            opened = record.getRecordingState() == AudioRecord.RECORDSTATE_RECORDING;
            return opened ? m.go() : -Media.FAILED;
        } finally {
            if (!opened) {
                if (m != null && m.link() != 0)
                    m.abandon();
                else
                    record.release();
            }
        }
    }

    private static final class Microphone extends Media.Session {
        private final AudioManager audio;
        private final boolean mayRoute;
        private final AudioRecord record;
        private final int rate, frames, channels;
        private boolean called;

        Microphone(Application app, AudioRecord record, int rate, int channels) {
            super("NepantlaMicrophone");
            audio = (AudioManager) app.getSystemService(Context.AUDIO_SERVICE);
            mayRoute = app.checkSelfPermission(Manifest.permission.MODIFY_AUDIO_SETTINGS)
                    == PackageManager.PERMISSION_GRANTED;
            this.record = record;
            this.rate = rate;
            this.frames = rate / 100;
            this.channels = channels;
        }

        void call() {
            if (!mayRoute) return;
            talk(audio, true);
            called = true;
        }

        @Override
        void serve() {
            Media.priority(Process.THREAD_PRIORITY_URGENT_AUDIO);
            long link = link();
            ByteBuffer pcm = ByteBuffer.allocateDirect(frames * channels * 2);
            AudioTimestamp stamp = new AudioTimestamp();
            for (long before = 0;; before += frames) {
                pcm.clear();
                // Read one audio period. A short read means recording stopped or the audio service disconnected.
                if (record.read(pcm, pcm.capacity(), AudioRecord.READ_BLOCKING) != pcm.capacity()) return;
                // Estimate when the first sample was captured from the recorder timestamp, falling back to one
                // period before arrival.
                long taken = record.getTimestamp(stamp, AudioTimestamp.TIMEBASE_MONOTONIC) == AudioRecord.SUCCESS
                        ? stamp.nanoTime + (before - stamp.framePosition) * 1000000000L / rate
                        : System.nanoTime() - 10000000L;
                // Lost frames can put our sample count behind the recorder's clock. Use the arrival time in that
                // case.
                if (Math.abs(System.nanoTime() - taken) > 500000000L) taken = System.nanoTime() - 10000000L;
                if (Media.send(link, pcm, frames, channels, taken) < 0) return;
            }
        }

        @Override
        void release() {
            record.release();
            if (called) talk(audio, false);
            called = false;
        }
    }

    // Keep communication mode active while any microphone is open. Preserve the output route of an existing call.
    private static synchronized void talk(AudioManager audio, boolean on) {
        if (on && calls++ == 0) {
            modeBefore = audio.getMode();
            switched = modeBefore != AudioManager.MODE_IN_COMMUNICATION;
            if (switched) {
                audio.setMode(AudioManager.MODE_IN_COMMUNICATION);
                routed = aloud(audio);
            }
            talking = true;
        } else if (!on && --calls == 0) {
            talking = false;
            if (routed) audio.clearCommunicationDevice();
            routed = false;
            if (switched && audio.getMode() == AudioManager.MODE_IN_COMMUNICATION) audio.setMode(modeBefore);
        }
    }

    // Prefer the speaker over the earpiece when no headset is connected.
    private static boolean aloud(AudioManager audio) {
        AudioDeviceInfo loud = null;
        for (AudioDeviceInfo d : audio.getAvailableCommunicationDevices()) {
            int type = d.getType();
            if (type == AudioDeviceInfo.TYPE_BUILTIN_SPEAKER)
                loud = d;
            else if (type != AudioDeviceInfo.TYPE_BUILTIN_EARPIECE)
                return false;
        }
        return loud != null && audio.setCommunicationDevice(loud);
    }

    private static AudioAttributes attributes(boolean call) {
        return new AudioAttributes.Builder()
                .setUsage(call ? AudioAttributes.USAGE_VOICE_COMMUNICATION : AudioAttributes.USAGE_MEDIA)
                .setContentType(call ? AudioAttributes.CONTENT_TYPE_SPEECH : AudioAttributes.CONTENT_TYPE_UNKNOWN)
                .build();
    }

    // Check each output buffer. Request focus after sustained sound and release it after silence.
    private static synchronized void heard(AudioManager audio, boolean sound) {
        long now = SystemClock.uptimeMillis();
        if (sound) {
            if (now - heardLast > QUIET_MS) heardSince = now;
            heardLast = now;
            boolean lasts = now - heardSince >= LASTS_MS;
            if (!talking && (again || lasts && !focused || refused && now - lastFocusRequestMs > QUIET_MS)) focus(audio, now);
        } else if (focused && volume > 0 && now - heardLast > QUIET_MS) {
            unfocus(audio);
        }
    }

    // Playback stopped entirely. If focus was lost, request it again when audio resumes.
    private static synchronized void stopped(AudioManager audio) {
        heard(audio, false);
        if (volume > 0 || !focused) return;
        audio.abandonAudioFocusRequest(focus);
        focused = false;
        refused = false;
        again = true;
    }

    private static void focus(AudioManager audio, long now) {
        again = false;
        focused = true;
        lastFocusRequestMs = now;
        volume = 0;
        int answer = audio.requestAudioFocus(focus);
        boolean before = refused;
        refused = answer == AudioManager.AUDIOFOCUS_REQUEST_FAILED;
        if (refused && !before) losses.incrementAndGet();
        if (answer == AudioManager.AUDIOFOCUS_REQUEST_GRANTED) volume = 1; // The listener handles delayed grants.
    }

    private static synchronized void unfocus(AudioManager audio) {
        if (focused) audio.abandonAudioFocusRequest(focus);
        focused = false;
        refused = false;
        again = false;
        volume = 1;
    }

    private static synchronized void prepare(Application app) {
        if (focus != null) return;
        focus = new AudioFocusRequest.Builder(AudioManager.AUDIOFOCUS_GAIN)
                .setAudioAttributes(attributes(false))
                .setAcceptsDelayedFocusGain(true)
                .setWillPauseWhenDucked(false)
                .setOnAudioFocusChangeListener(new AudioManager.OnAudioFocusChangeListener() {
                    @Override
                    public void onAudioFocusChange(int change) {
                        if (!focused) return;
                        volume = change == AudioManager.AUDIOFOCUS_GAIN ? 1
                                : change == AudioManager.AUDIOFOCUS_LOSS_TRANSIENT_CAN_DUCK ? DUCKED : 0;
                        if (change == AudioManager.AUDIOFOCUS_LOSS) losses.incrementAndGet();
                    }
                }, Factory.MAIN)
                .build();
        app.registerActivityLifecycleCallbacks(new Application.ActivityLifecycleCallbacks() {
            @Override
            public void onActivityResumed(Activity a) {
                if (volume == 0) again = true;
            }

            @Override
            public void onActivityCreated(Activity a, Bundle b) {}

            @Override
            public void onActivityStarted(Activity a) {}

            @Override
            public void onActivityPaused(Activity a) {}

            @Override
            public void onActivityStopped(Activity a) {}

            @Override
            public void onActivitySaveInstanceState(Activity a, Bundle b) {}

            @Override
            public void onActivityDestroyed(Activity a) {}
        });
    }

    static int speaker(Application app, int rate, int channels) {
        if (!valid(rate, channels)) return -Media.FAILED;
        prepare(app);
        AudioManager audio = (AudioManager) app.getSystemService(Context.AUDIO_SERVICE);
        Speaker s = new Speaker(audio, rate, channels);
        if (!s.make() || !s.connect()) {
            s.release();
            return -Media.FAILED;
        }
        return s.go();
    }

    private static final class Speaker extends Media.Session {
        private final AudioManager audio;
        private final int rate, channels;
        private AudioTrack track;
        private boolean call;
        private int taken, head; // Frames submitted and played, using the same wraparound as the playback head.

        Speaker(AudioManager audio, int rate, int channels) {
            super("NepantlaSpeaker");
            this.audio = audio;
            this.rate = rate;
            this.channels = channels;
        }

        boolean make() {
            int mask = channels == 1 ? AudioFormat.CHANNEL_OUT_MONO : AudioFormat.CHANNEL_OUT_STEREO;
            int least = AudioTrack.getMinBufferSize(rate, mask, AudioFormat.ENCODING_PCM_16BIT);
            if (least <= 0) return false;
            call = talking;
            taken = head = 0;
            try {
                track = new AudioTrack.Builder()
                        .setAudioAttributes(attributes(call))
                        .setAudioFormat(new AudioFormat.Builder().setEncoding(AudioFormat.ENCODING_PCM_16BIT)
                                .setSampleRate(rate).setChannelMask(mask).build())
                        .setTransferMode(AudioTrack.MODE_STREAM)
                        .setPerformanceMode(AudioTrack.PERFORMANCE_MODE_LOW_LATENCY)
                        .setBufferSizeInBytes(Math.max(least, rate / 100 * channels * 2 * 4))
                        .build();
                // The page queues too little audio to reach the default startup threshold of one full buffer.
                track.setStartThresholdInFrames(rate / 100);
            } catch (RuntimeException e) {
                Log.w(Factory.TAG, "speaker: " + e);
                release();
                return false;
            }
            return true;
        }

        private static boolean audible(ByteBuffer pcm, int samples) {
            for (int i = 0; i < samples; i++) {
                int v = pcm.getShort(2 * i);
                if (v > AUDIBLE || v < -AUDIBLE) return true;
            }
            return false;
        }

        // Estimate the number of frames still in transit using the output timestamp. Return zero if unavailable.
        private int onTheWay(AudioTimestamp stamp) {
            if (!track.getTimestamp(stamp)) return 0;
            long heard = stamp.framePosition + (System.nanoTime() - stamp.nanoTime) * rate / 1000000000L;
            long left = (head - (int) heard);
            return (int) Math.max(0, Math.min(left, rate));
        }

        @Override
        void serve() {
            Media.priority(Process.THREAD_PRIORITY_URGENT_AUDIO);
            long link = link();
            AudioTimestamp stamp = new AudioTimestamp();
            ByteBuffer pcm = ByteBuffer.allocateDirect(ROOM).order(ByteOrder.nativeOrder());
            int bytes = 2 * channels;
            // Track frames received, consumed by the playback clock and reported to the page separately.
            long receivedFrames = 0, consumedFrames = 0, reportedFrames = 0;
            long lastProgressMs = 0, lastUpdateMs = 0;
            float set = 1;
            int paused = losses.get();
            pcm.limit(0);
            for (;;) {
                int lost = losses.get();
                if (paused != lost && Media.suspend(link)) paused = lost;
                if (!pcm.hasRemaining()) {
                    boolean playing = track.getPlayState() == AudioTrack.PLAYSTATE_PLAYING;
                    int wait = receivedFrames > consumedFrames ? TICK_MS : playing || focused ? IDLE_MS : -1;
                    pcm.clear();
                    int frames = Media.receive(link, pcm, channels, wait);
                    if (frames == PAUSE) {
                        // Stop playback and count the flushed frames as consumed.
                        pcm.limit(0);
                        track.pause();
                        track.flush();
                        taken = head = 0;
                        stopped(audio);
                    } else if (frames < 0) {
                        return;
                    } else if (frames > 0) {
                        pcm.limit(frames * bytes);
                        receivedFrames += frames;
                        heard(audio, audible(pcm, frames * channels));
                    } else {
                        pcm.limit(0);
                        if (wait == IDLE_MS) {
                            stopped(audio);
                            if (playing) track.pause();
                        } else {
                            heard(audio, false);
                        }
                    }
                }
                if (pcm.hasRemaining()) {
                    if (call != talking) {
                        // Switch output streams when the microphone opens or closes. Count any frames left on the
                        // old track as played.
                        track.release();
                        if (!make()) return;
                        set = 1;
                    }
                    boolean stood = track.getPlayState() != AudioTrack.PLAYSTATE_PLAYING;
                    if (stood) track.play();
                    if (stood || taken == head) lastProgressMs = SystemClock.uptimeMillis();
                    int n = track.write(pcm, pcm.remaining(), AudioTrack.WRITE_NON_BLOCKING);
                    if (n < 0) return;
                    taken += n / bytes;
                    if (n == 0) SystemClock.sleep(TICK_MS);
                }
                float wanted = call ? 1 : volume; // Keep call volume at full gain regardless of media focus.
                if (set != wanted) {
                    set = wanted;
                    track.setVolume(set);
                }
                int now = track.getPlaybackHeadPosition();
                long ms = SystemClock.uptimeMillis();
                if (now != head) lastProgressMs = ms;
                head = now;
                int left = pcm.remaining() / bytes + Math.max(0, taken - head);
                if (left > 0 && ms - lastProgressMs > STUCK_MS) {
                    // If playback stalls, advance the clock using elapsed time and discard any unwritten samples.
                    // This keeps the page running and lets the thread resume reading from the socket.
                    consumedFrames = Math.min(receivedFrames, consumedFrames + (ms - lastUpdateMs) * rate / 1000);
                    pcm.limit(pcm.position());
                } else {
                    consumedFrames = Math.max(consumedFrames, receivedFrames - left);
                }
                lastUpdateMs = ms;
                if (consumedFrames != reportedFrames) {
                    if (!Media.played(link, consumedFrames, onTheWay(stamp))) return;
                    reportedFrames = consumedFrames;
                }
            }
        }

        @Override
        void release() {
            if (track != null) track.release();
            track = null;
            for (Media.Session s : Media.live()) if (s != this && s instanceof Speaker) return;
            unfocus(audio);
        }
    }
}
