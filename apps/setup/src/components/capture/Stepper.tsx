import type { Step } from '../../lib/captureDraft.ts';

export interface StepTab {
  readonly step: Step;
  readonly name: string;
}

/**
 * The steps a value is set up in: where it shows, then how to read it, which for a number that picks its reference is
 * its characters. The second step reads the live window and saves.
 */
export function stepTabs(picksReference: boolean): readonly StepTab[] {
  return [
    { step: 'where', name: 'Where to read' },
    { step: 'how', name: picksReference ? 'Characters' : 'How to read it' },
  ];
}

export function nextFromWhere(picksReference: boolean): string {
  return picksReference ? 'Next: characters' : 'Next: how to read it';
}

interface Props {
  readonly tabs: readonly StepTab[];
  readonly current: Step;
  readonly done: (step: Step) => boolean;
  readonly onStep: (step: Step) => void;
}

export function Stepper({ tabs, current, done, onStep }: Props) {
  return (
    <div className="stepper" role="group" aria-label="Steps">
      {tabs.map((tab, number) => {
        const isCurrent = tab.step === current;
        const finished = !isCurrent && done(tab.step);
        return (
          <button
            key={tab.step}
            type="button"
            className="step-tab"
            aria-current={isCurrent ? 'step' : undefined}
            onClick={() => {
              onStep(tab.step);
            }}
          >
            <span className={finished ? 'num done' : 'num'}>{finished ? '✓' : `${number + 1}`}</span>
            {tab.name}
          </button>
        );
      })}
    </div>
  );
}
