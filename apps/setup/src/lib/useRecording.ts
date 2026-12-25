// Recording a region on the capture screen: its readings, their pictures, and its commands.

import { useEffect, useReducer, useRef, useState } from 'react';

import type { ExampleSpec, RecordingSettings, RecordingView } from './bindings.ts';
import { recordedReading, recordingState, startRecording } from './api.ts';
import type { Picture } from './pixels.ts';
import { background } from './repeat.ts';
import { type CropAsks, type Crops, cropAskFailed, cropsToAsk, NO_CROP_ASKS, NO_CROPS, withCrop } from './review.ts';
import { type Recorder, useRecorder } from './useRecorder.ts';

/** Whether the recording's state still changes: it records, or the text reader is still reading a reading. */
function stillRead(view: RecordingView): boolean {
  return view.recording || view.readings.some((reading) => reading.text.kind === 'pending');
}

/** The widest a recorded reading is asked for: a region is small, and review shows it a few times larger. */
const CROP_WIDTH = 480;

/** How long a reading whose picture could not be fetched waits before it is asked for again. */
const CROP_RETRY_MS = 1000;

/**
 * What a recording records: a region drawn on a screenshot of `app`'s window, in that place alone or wherever the
 * window shows text like it or like one of the `examples`, the reference's boxes. As the window changes size the region stays at the side it is nearest.
 */
type Recordable = Omit<RecordingSettings, 'windowSize'> & {
  readonly app: string;
  readonly drawnOn: number;
  readonly examples: readonly ExampleSpec[];
};

/**
 * The session's recording, kept current while it records or its text is still being read, with each reading's
 * pixels. Leaving the component that uses it stops the recording it started, since it samples the window until it
 * stops.
 */
export function useRecording(active = true): Omit<Recorder<RecordingView>, 'start'> & {
  /** Each recorded reading's pixels, by its index, once they arrive. */
  readonly crops: ReadonlyMap<number, Picture>;
  /**
   * Starts a new recording of `settings`, or with `more` goes on with the stopped one; `onStarted` runs once it has
   * started.
   */
  readonly start: (settings: Recordable, more: boolean, onStarted: () => void) => Promise<void>;
} {
  const recorder = useRecorder(recordingState, stillRead, active);
  const { view } = recorder;
  // Each recorded reading's pixels, for the recording they belong to.
  const [crops, setCrops] = useState<Crops>(NO_CROPS);
  useEffect(() => {
    if (!active) {
      setCrops(NO_CROPS);
    }
  }, [active]);

  // Fetches the pixels of each reading that has none yet, once, and again after a pause when the ask fails, up to
  // `CROP_TRIES` asks in all.
  const asked = useRef<CropAsks>(NO_CROP_ASKS);
  const [retries, retry] = useReducer((count: number) => count + 1, 0);
  const readingCount = view?.readings.length ?? 0;
  const recordingId = view?.id ?? null;
  useEffect(() => {
    if (recordingId === null) {
      return;
    }
    const { asks, indexes } = cropsToAsk(asked.current, recordingId, readingCount);
    asked.current = asks;
    for (const index of indexes) {
      const ask = async (): Promise<void> => {
        try {
          const picture = await recordedReading(recordingId, index, CROP_WIDTH);
          if (picture !== null) {
            setCrops((current) => withCrop(current, asked.current.id, recordingId, index, picture));
          }
        } catch (error: unknown) {
          const failed = cropAskFailed(asked.current, recordingId, index);
          asked.current = failed.asks;
          if (failed.retry) {
            setTimeout(retry, CROP_RETRY_MS);
          }
          throw error;
        }
      };
      background(ask());
    }
  }, [recordingId, readingCount, retries]);

  // The owner refuses to go on with other settings rather than start over,
  // so kept readings and review edits are never dropped without a discard.
  const start = async (settings: Recordable, more: boolean, onStarted: () => void): Promise<void> => {
    const { app, region, drawnOn, scope, examples } = settings;
    await recorder.start(
      async () => startRecording({ app, region, screenshot: drawnOn, scope, examples }, more),
      () => {
        if (!more) {
          // A new recording replaced the old one, whose readings' pixels go with it.
          setCrops(NO_CROPS);
        }
        onStarted();
      },
    );
  };

  const discard = async (): Promise<boolean> => {
    const gone = await recorder.discard();
    if (gone) {
      setCrops(NO_CROPS);
    }
    return gone;
  };

  return {
    ...recorder,
    crops: crops.id === recordingId ? crops.pictures : new Map<number, Picture>(),
    start,
    discard,
  };
}
