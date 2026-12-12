/**
 * The shared chart controls (`ChartDesignGroups`: trendlines, error bars, the series dialog) give a
 * series' look as `seriesFormat: [{index, ...look}]`. Slide's `drawing.chart` takes a value in one
 * form, the one `drawing.describe` reads: a series' look is in its `series[]` entry, by the series'
 * place. The editor writes the controls' change in that form before it runs: each series as
 * `drawing.describe` reads it (`name`, `values`, unchanged), with the look the control gave.
 */

type Look = Record<string, unknown> & { index?: number }
type Described = { objects?: Array<{ id: string; chart?: { series?: Array<{ name: unknown; values: unknown }> } }> }

/** `params` with any `seriesFormat` written into `series[]` entries; the same `params` without one. */
export async function seriesLooksInEntries(
  params: Record<string, unknown>,
  describe: () => Promise<Described | null>,
): Promise<Record<string, unknown>> {
  const looks = params.seriesFormat
  if (!Array.isArray(looks)) return params
  const { seriesFormat: _, ...rest } = params
  const ids = Array.isArray(params.ids) ? params.ids : []
  const chart = (await describe())?.objects?.find((object) => ids.includes(object.id))?.chart
  const series = (chart?.series ?? []).map(({ name, values }) => ({ name, values }) as Record<string, unknown>)
  for (const look of looks as Look[]) {
    const { index, ...members } = look
    if (typeof index === 'number' && series[index]) Object.assign(series[index], members)
  }
  return { ...rest, series }
}
