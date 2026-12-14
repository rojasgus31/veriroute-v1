import React from "react";

export const SUNROUTE_PLATES_MAIN = [
  "52.36,31.35 52.37,20.6 61.73,8.84 69.7,11.33 77.61,16.51 84.67,24.9 69.12,27.53 61.52,35.15 57.08,32.91",
  "64.85,38.48 72.47,30.88 87.4,29.18 91.28,36.59 93.2,45.84 92.26,56.77 79.4,47.63 68.65,47.64 67.09,42.92",
  "68.65,52.36 79.4,52.37 91.16,61.73 88.67,69.7 83.49,77.61 75.1,84.67 72.47,69.12 64.85,61.52 67.09,57.08",
  "61.52,64.85 69.12,72.47 70.82,87.4 63.41,91.28 54.16,93.2 43.23,92.26 52.37,79.4 52.36,68.65 57.08,67.09",
  "47.64,68.65 47.63,79.4 38.27,91.16 30.3,88.67 22.39,83.49 15.33,75.1 30.88,72.47 38.48,64.85 42.92,67.09",
  "35.15,61.52 27.53,69.12 12.6,70.82 8.72,63.41 6.8,54.16 7.74,43.23 20.6,52.37 31.35,52.36 32.91,57.08",
  "31.35,47.64 20.6,47.63 8.84,38.27 11.33,30.3 16.51,22.39 24.9,15.33 27.53,30.88 35.15,38.48 32.91,42.92",
  "38.48,35.15 30.88,27.53 29.18,12.6 36.59,8.72 45.84,6.8 56.77,7.74 47.63,20.6 47.64,31.35 42.92,32.91"
] as const;

export const SUNROUTE_PLATES_SHADE = [
  "59.72,29.15 66.74,22.14 84.67,24.9 69.12,27.53 61.52,35.15",
  "71.61,42.13 81.53,42.14 92.26,56.77 79.4,47.63 68.65,47.64",
  "70.85,59.72 77.86,66.74 75.1,84.67 72.47,69.12 64.85,61.52",
  "57.87,71.61 57.86,81.53 43.23,92.26 52.37,79.4 52.36,68.65",
  "40.28,70.85 33.26,77.86 15.33,75.1 30.88,72.47 38.48,64.85",
  "28.39,57.87 18.47,57.86 7.74,43.23 20.6,52.37 31.35,52.36",
  "29.15,40.28 22.14,33.26 24.9,15.33 27.53,30.88 35.15,38.48",
  "42.13,28.39 42.14,18.47 56.77,7.74 47.63,20.6 47.64,31.35"
] as const;

export const SUNROUTE_PLATE_NOTCHES = [
  "M73.51 14.48 L67.5 19.69 L60.93 20.78",
  "M91.74 41.51 L83.81 40.94 L78.39 37.06",
  "M85.52 73.51 L80.31 67.5 L79.22 60.93",
  "M58.49 91.74 L59.06 83.81 L62.94 78.39",
  "M26.49 85.52 L32.5 80.31 L39.07 79.22",
  "M8.26 58.49 L16.19 59.06 L21.61 62.94",
  "M14.48 26.49 L19.69 32.5 L20.78 39.07",
  "M41.51 8.26 L40.94 16.19 L37.06 21.61"
] as const;

export const SUNROUTE_CHANNELS = [
  "M50.0 34.8 L50.0 20.5 L59.35 7.82",
  "M60.75 39.25 L70.86 29.14 L86.43 26.79",
  "M65.2 50.0 L79.5 50.0 L92.18 59.35",
  "M60.75 60.75 L70.86 70.86 L73.21 86.43",
  "M50.0 65.2 L50.0 79.5 L40.65 92.18",
  "M39.25 60.75 L29.14 70.86 L13.57 73.21",
  "M34.8 50.0 L20.5 50.0 L7.82 40.65",
  "M39.25 39.25 L29.14 29.14 L26.79 13.57"
] as const;

interface SunRouteLogoProps {
  size?: number;
  className?: string;
  withBackdrop?: boolean;
}

export function SunRouteLogo({
  size = 24,
  className,
  withBackdrop = false,
}: SunRouteLogoProps) {
  return (
    <svg
      width={size}
      height={size}
      viewBox="0 0 100 100"
      fill="none"
      aria-hidden="true"
      className={className}
    >
      {withBackdrop && <rect width="100" height="100" rx="22" fill="#0B0D14" />}
      <circle cx="50" cy="50" r="15.2" stroke="#00E599" strokeOpacity="0.25" strokeWidth="6" />
      {SUNROUTE_PLATES_MAIN.map((points, i) => (
        <polygon key={`m-${i}`} points={points} fill="#EEF0F5" />
      ))}
      {SUNROUTE_PLATES_SHADE.map((points, i) => (
        <polygon key={`s-${i}`} points={points} fill="#D2D9E6" />
      ))}
      {SUNROUTE_PLATE_NOTCHES.map((d, i) => (
        <path
          key={`n-${i}`}
          d={d}
          stroke="#0B0D14"
          strokeWidth="1.25"
          strokeLinecap="round"
          strokeLinejoin="round"
        />
      ))}
      {SUNROUTE_CHANNELS.map((d, i) => (
        <path
          key={`t-${i}`}
          d={d}
          stroke="#0B0D14"
          strokeWidth="4.4"
          strokeLinecap="butt"
          strokeLinejoin="round"
        />
      ))}
      {SUNROUTE_CHANNELS.map((d, i) => (
        <path
          key={`c-${i}`}
          d={d}
          stroke="#00E599"
          strokeWidth="2.1"
          strokeLinecap="butt"
          strokeLinejoin="round"
        />
      ))}
      <circle cx="50" cy="50" r="15.2" fill="#0B0D14" stroke="#00E599" strokeWidth="2.6" />
    </svg>
  );
}
