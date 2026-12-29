import { useState } from 'react';
import { Icon } from './Icon';

interface SafeImageProps {
  src: string;
  alt: string;
  className?: string;
  fallbackIcon?: string;
  fallbackLabel?: string;
}

export function SafeImage({
  src,
  alt,
  className = '',
  fallbackIcon = 'photo',
  fallbackLabel,
}: SafeImageProps) {
  const [failed, setFailed] = useState(false);

  if (failed || !src) {
    return (
      <div
        role="img"
        aria-label={alt}
        className={`flex flex-col items-center justify-center gap-1 bg-gradient-to-br from-light-surface-container-low via-light-surface-container to-light-surface-variant text-light-on-surface-variant select-none ${className}`}
      >
        {fallbackLabel ? (
          <span className="font-headline font-semibold text-base text-light-primary">
            {fallbackLabel}
          </span>
        ) : (
          <Icon name={fallbackIcon} size={24} className="text-light-primary/60" />
        )}
      </div>
    );
  }

  return (
    <img
      src={src}
      alt={alt}
      loading="lazy"
      referrerPolicy="no-referrer"
      onError={() => setFailed(true)}
      className={className}
    />
  );
}
