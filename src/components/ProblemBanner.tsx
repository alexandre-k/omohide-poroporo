import { useEffect, useState } from 'react';
import { api, type Problem } from '../api/client';
import { Icon } from './Icon';

/** What does not work right now. The server tells only owners; for others the list is empty. */
export function ProblemBanner() {
  const [problems, setProblems] = useState<Problem[]>([]);

  useEffect(() => {
    const load = () => {
      if (document.visibilityState !== 'visible') return;
      // A banner about problems must not become one: without an answer, the last one stays.
      void api.getProblems().then(setProblems).catch(() => undefined);
    };
    load();
    document.addEventListener('visibilitychange', load);
    return () => document.removeEventListener('visibilitychange', load);
  }, []);

  return <ProblemList problems={problems} />;
}

export function ProblemList({ problems }: { problems: Problem[] }) {
  if (problems.length === 0) return null;
  return (
    <section aria-label="アルバムの問題" className="flex flex-col gap-gutter-sm mb-gutter-lg">
      {problems.map((problem) => (
        <details
          key={problem.id}
          className="group rounded-md bg-light-error-container text-light-on-error-container"
        >
          <summary className="flex items-center gap-gutter-sm px-gutter-lg py-gutter-md cursor-pointer list-none [&::-webkit-details-marker]:hidden rounded-md focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-light-error">
            <Icon name="error" size={20} />
            <span className="flex-1 min-w-0 font-title text-title-sm">{problem.title}</span>
            <Icon
              name="expand_more"
              size={20}
              className="transition-transform group-open:rotate-180"
            />
          </summary>
          <div className="px-gutter-lg pb-gutter-lg flex flex-col gap-gutter-sm font-body text-body-sm text-pretty">
            <p>{problem.happened}</p>
            <p>{problem.means}</p>
            <p>
              <strong className="font-semibold">直し方：</strong>
              {problem.fix}
            </p>
            <a
              href={problem.help_url}
              target="_blank"
              rel="noreferrer"
              className="self-start underline font-label text-label-md"
            >
              くわしい手順（英語）
            </a>
          </div>
        </details>
      ))}
    </section>
  );
}
