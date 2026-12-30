import { useEffect, useState } from 'react';
import { Icon } from '../components/Icon';

const LOOK_MS = 1000;

const read = () => {
  const now = new Date();
  return {
    day: `${now.getMonth() + 1}月${now.getDate()}日`,
    time: `${now.getHours()}:${String(now.getMinutes()).padStart(2, '0')}`,
  };
};

/** The clock of this tablet or phone. */
export function useClock() {
  const [clock, setClock] = useState(read);
  useEffect(() => {
    const timer = setInterval(() => {
      const now = read();
      setClock((shown) => (shown.time === now.time && shown.day === now.day ? shown : now));
    }, LOOK_MS);
    return () => clearInterval(timer);
  }, []);
  return clock;
}

/** Above the frame. */
export function ClockStrip() {
  const { day, time } = useClock();
  return (
    <div className="ss-strip flex items-center justify-between gap-gutter-sm px-gutter-sm text-light-on-surface-variant whitespace-nowrap">
      <span className="flex items-center gap-gutter-xs font-label text-label-md">
        <Icon name="wb_sunny" size={16} className="text-light-primary" />
        家族のあたたかな時間
      </span>
      <span className="font-mono text-mono-sm tabular-nums">
        {day} · {time}
      </span>
    </div>
  );
}

/** Beside the words when the frame fills the screen, to be read from across the room. */
export function WallClock() {
  const { day, time } = useClock();
  return (
    <p className="ss-wall-clock tabular-nums">
      <span>{time}</span>
      <span>{day}</span>
    </p>
  );
}
