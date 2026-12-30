import { useEffect, useState } from 'react';

/** Two fingers made the page larger. Stays true, so that zooming out loads nothing again. */
export function useZoomed(): boolean {
  const [zoomed, setZoomed] = useState(false);
  useEffect(() => {
    const viewport = window.visualViewport;
    if (!viewport) return;
    const look = () => setZoomed((was) => was || viewport.scale > 1.2);
    look();
    viewport.addEventListener('resize', look);
    return () => viewport.removeEventListener('resize', look);
  }, []);
  return zoomed;
}
