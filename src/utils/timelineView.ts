import type { MemberId } from '../types';
import { nextDay } from './dates';
import type { MomentOrder, MomentQuery } from './momentPages';

/** What the timeline is showing. Everything set here applies together. */
export interface TimelineView {
  people: MemberId[];
  text: string;
  order: MomentOrder;
  jump: DayJump | null;
}

export interface DayJump {
  /** The day the list starts with. */
  shown: Date;
  /** The day that was asked for, when it has no photos. */
  missed?: Date;
}

export const WHOLE_TIMELINE: TimelineView = {
  people: [],
  text: '',
  order: 'captured',
  jump: null,
};

export function isNarrowed(view: TimelineView): boolean {
  return view.people.length > 0 || view.text !== '';
}

export function toQuery({ people, text, order, jump }: TimelineView): MomentQuery {
  return {
    people,
    order,
    ...(text && { text }),
    ...(jump && { before: nextDay(jump.shown).getTime() / 1000 }),
  };
}

export function narrow(
  view: TimelineView,
  to: Partial<Pick<TimelineView, 'people' | 'text'>>,
): TimelineView {
  // `missed` was true of the choice before.
  return { ...view, ...to, jump: view.jump && { shown: view.jump.shown } };
}

export function inOrder(view: TimelineView, order: MomentOrder): TimelineView {
  return { ...view, order, jump: null };
}
