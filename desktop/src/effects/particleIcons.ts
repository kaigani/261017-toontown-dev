// The particle types' icons (06 §3.8.5, §5.1; M7 C7.3b, design note reviews/M7-design-particles-window.md §6.2, §7), as
// outlines in a 16 x 16 box that the page's buttons and the Timeline's canvas both stroke. Told apart by shape alone.

const ICONS: Readonly<Record<string, string>> = {
  rain: 'M5 1.500l-1.500 5M10 1.500l-1.500 5M14.500 2.500l-1.500 5M6.500 9l-1.500 5M12 9.500l-1.500 5',
  snow: 'M8 1.500v13M2.400 4.750l11.200 6.500M13.600 4.750l-11.200 6.500M6 2.500l2 2 2-2M6 13.500l2-2 2 2',
  hail: 'M6 4.500a2 2 0 1 1-4 0a2 2 0 1 1 4 0M14 6.500a2 2 0 1 1-4 0a2 2 0 1 1 4 0M8.500 12a2 2 0 1 1-4 0a2 2 0 1 1 4 0',
  fog: 'M1 4.500c2.300-2 4.700 2 7 0s4.700 2 7 0M1 8c2.300-2 4.700 2 7 0s4.700 2 7 0M1 11.500c2.300-2 4.700 2 7 0s4.700 2 7 0',
  cloud: 'M4.500 12.500a3 3 0 0 1-.300-6a4 4 0 0 1 7.600-.800a3.400 3.400 0 0 1-.200 6.800z',
  eruption: 'M1 14.500l4.500-6.500h5l4.500 6.500zM8 6v-4.500M5.200 5.500l-2-3M10.800 5.500l2-3',
  shatter: 'M2 2h12v12h-12zM9 2l-2.500 5.500l-4.500 1.500M6.500 7.500l4 2l3.500-2M10.500 9.500l-1.500 4.500',
  magic: 'M6.500 3l1.500 4l4 1.500l-4 1.500l-1.500 4l-1.500-4l-4-1.500l4-1.500zM13 1.500v4M11 3.500h4',
  explosion:
    'M8 1l1.500 4l4-2l-2 4l3.500 1.500l-3.500 1.500l1.500 4l-4-2l-1.500 3.500l-1.500-4l-4 1.500l2-3.500l-3-2l4-.500l-1.500-4l3 2z',
  splash: 'M1.500 12c2 2.500 11 2.500 13 0M8 9.500v-7M4.500 10l-2-5M11.500 10l2-5',
  fire: 'M8 1.500c.500 3 4.500 4.500 4.500 8.500a4.500 4.500 0 0 1-9 0c0-2 1-3 1.800-4c.400 1.200 1 1.600 1.600 1.600c.600-1.600-.400-3.600 1.100-6.100z',
  celestial:
    'M10.500 8a2.500 2.500 0 1 1-5 0a2.500 2.500 0 1 1 5 0M8 1v2.500M8 12.500v2.500M1 8h2.500M12.500 8h2.500M3 3l1.800 1.800M11.200 11.200l1.800 1.800M13 3l-1.800 1.800M4.800 11.200l-1.800 1.800',
};

/** A block of a type another version made (06 §3.8.5): a question mark in a square. */
const UNKNOWN =
  'M1.500 1.500h13v13h-13zM6 6.200a2 2 0 1 1 2.900 1.800c-.600.300-.900.700-.900 1.500M8 11.300v.600';

/** The outline of `type`'s icon, or the unknown type's. */
export const particleIcon = (type: string): string => ICONS[type] ?? UNKNOWN;
