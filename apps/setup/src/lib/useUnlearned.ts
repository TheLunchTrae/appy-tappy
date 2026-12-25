// The saved pictures a reference being edited can't learn, which a save would refuse. The editor shows each with its picture, since no box and no screenshot shows it, so the user can
// leave it out.

import { useState } from 'react';

import type { ReferenceRef, SampleDef, UnlearnedSample } from './bindings.ts';
import { samplePicture, unlearnedSamples } from './api.ts';
import type { ReferenceSaving } from './check.ts';
import type { Picture } from './pixels.ts';
import { useAnswer } from './request.ts';
import { background } from './repeat.ts';

/** The widest a saved picture is fetched, which the row's crop scales down. */
const CROP_WIDTH = 240;

/** What the setup app is asked about a saved reference's pictures. */
interface Asked {
  readonly reference: ReferenceRef;
  readonly dropped: readonly string[];
  /** The file names of its saved pictures, which are asked about again when they change. */
  readonly saved: readonly string[];
}

/**
 * What `saving` asks about the pictures `samples` of its saved reference, or null when it saves a new reference or
 * nothing. The boxes and readings a reference adds are not in it: its saved pictures are learned before them.
 */
export function unlearnedAsk(saving: ReferenceSaving | null, samples: readonly SampleDef[]): Asked | null {
  if (saving === null) {
    return null;
  }
  const { reference, dropped } = saving.kind === 'settings' ? saving : saving.characters;
  return reference === null ? null : { reference, dropped, saved: samples.map((sample) => sample.image) };
}

const NONE: readonly UnlearnedSample[] = [];

/** The saved pictures a reference can't learn, and the pixels of those that have arrived, by file name. */
export interface Unlearned {
  readonly samples: readonly UnlearnedSample[];
  readonly pictures: ReadonlyMap<string, Picture>;
}

/**
 * The saved pictures, of `samples`, that the reference `saving` saves can't learn, as the setup app answers for
 * them, with their pixels; none while `saving` is null, it saves a new reference, or the answer has not arrived. It
 * asks again once the pictures left out or the saved pictures change. An ask that fails answers none, and saving
 * says what is wrong.
 */
export function useUnlearned(saving: ReferenceSaving | null, samples: readonly SampleDef[]): Unlearned {
  const [pictures, setPictures] = useState<ReadonlyMap<string, Picture>>(new Map());
  const fetchPicture = async (reference: ReferenceRef, image: string): Promise<void> => {
    const picture = await samplePicture(reference, image, CROP_WIDTH);
    if (picture !== null) {
      setPictures((current) => new Map(current).set(image, picture));
    }
  };
  const { answer } = useAnswer(unlearnedAsk(saving, samples), async ({ reference, dropped }) => {
    const unlearned = await unlearnedSamples(reference, dropped);
    for (const { image } of unlearned) {
      background(fetchPicture(reference, image));
    }
    return unlearned;
  });
  return { samples: answer ?? NONE, pictures };
}
