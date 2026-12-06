// The Motion recording panel's model (05 §14.2; design note 10 §6): `anim.record.options.get`'s answer. Pure.

export interface RecordOptions {
  readonly captureSpeed: number;
  readonly smoothness: number;
  readonly autoExtendExposure: boolean;
}

/** `anim.record.options.get`'s answer, or null when it is not one. */
export function parseRecordOptions(v: unknown): RecordOptions | null {
  const o = v as Partial<Record<keyof RecordOptions, unknown>> | null;
  if (
    typeof o?.captureSpeed !== 'number' ||
    typeof o.smoothness !== 'number' ||
    typeof o.autoExtendExposure !== 'boolean'
  ) {
    return null;
  }
  return { captureSpeed: o.captureSpeed, smoothness: o.smoothness, autoExtendExposure: o.autoExtendExposure };
}
