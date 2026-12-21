//! The readiness probe of a show.
//!
//! The latency from the shortcut press until the panel can take input is
//! measured per show, and the sample only means something when the input is
//! really painted, enabled and focused. The facts come from the DOM, the
//! decision is here, so it can be tested without a window.

export interface InputFacts {
  /** True when the input element exists. */
  present: boolean;
  disabled: boolean;
  readOnly: boolean;
  /** True when the element has no offset parent, so it is not painted. */
  detached: boolean;
  /** True when the document owns the keyboard. */
  documentFocused: boolean;
  /** True when the input is the active element. */
  activeElement: boolean;
}

/** The number of frames the fallback poll waits for the focus. */
export const READY_ATTEMPTS = 12;

/**
//! True when the panel can take input right now.
//!
//! Every fact is required: a painted but unfocused input would report a
//! latency the user cannot feel, and a focused but disabled one would report
//! a panel that refuses the first keystrokes.
*/
export function inputIsReady(facts: InputFacts): boolean {
  return (
    facts.present &&
    !facts.disabled &&
    !facts.readOnly &&
    !facts.detached &&
    facts.documentFocused &&
    facts.activeElement
  );
}

export interface ReadyProbeState {
  /** The show the probe belongs to. */
  generation: number;
  /** The frame budget that is left. */
  attempts: number;
  /** True once the probe reported, whatever it reported. */
  finished: boolean;
}

export function startProbe(generation: number, attempts = READY_ATTEMPTS): ReadyProbeState {
  return { generation, attempts, finished: false };
}

/**
//! One step of the probe.
//!
//! A finished probe does nothing, so the focus listener and the frame loop
//! cannot report twice for the same show. When the budget runs out the probe
//! finishes with `ready: false`, which is a sample of its own: the panel was
//! shown but never became usable.
*/
export function stepProbe(
  probe: ReadyProbeState,
  facts: InputFacts,
): { next: ReadyProbeState; report: boolean | null } {
  if (probe.finished) return { next: probe, report: null };
  if (inputIsReady(facts)) {
    return { next: { ...probe, finished: true }, report: true };
  }
  if (probe.attempts <= 0) {
    return { next: { ...probe, finished: true }, report: false };
  }
  return { next: { ...probe, attempts: probe.attempts - 1 }, report: null };
}

/**
//! Gives up on a probe and reports it as not ready.
//!
//! A probe that already reported is left alone: `null` means "nothing to
//! report", so a second cancel — a hide right after a show that already
//! succeeded — cannot overwrite the sample of that show.
*/
export function cancelProbe(
  probe: ReadyProbeState,
): { next: ReadyProbeState; report: boolean | null } {
  if (probe.finished) return { next: probe, report: null };
  return { next: { ...probe, finished: true }, report: false };
}
