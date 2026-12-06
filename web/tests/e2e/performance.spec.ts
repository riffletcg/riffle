import {expect, pages, test} from './site.ts';

// A cable connection: 5 megabits a second down, 1 up, and 28 milliseconds of
// delay on every request.
const cable = {
  offline: false,
  downloadThroughput: (5_000_000 / 8) | 0,
  uploadThroughput: (1_000_000 / 8) | 0,
  latency: 28,
};

// A run of tests shares one processor, so the timings are taken one at a time.
test.describe.configure({mode: 'serial'});

for (const path of pages) {
  test(`${path} is ready within three seconds on a cable connection`, async ({
    page,
  }) => {
    const sizes: Array<{sent: number; whole: number}> = [];
    page.on('requestfinished', async request => {
      const response = await request.response();
      sizes.push({
        sent: (await request.sizes()).responseBodySize,
        whole: (await response!.body()).length,
      });
    });

    const network = await page.context().newCDPSession(page);
    await network.send('Network.enable');
    await network.send('Network.emulateNetworkConditions', cable);
    await page.goto(path, {waitUntil: 'networkidle'});

    const timing = await page.evaluate(
      () =>
        new Promise<{ready: number; paint: number; shift: number}>(resolve => {
          let paint = 0;
          let shift = 0;
          new PerformanceObserver(list => {
            paint = list.getEntries().at(-1)!.startTime;
          }).observe({type: 'largest-contentful-paint', buffered: true});
          new PerformanceObserver(list => {
            for (const entry of list.getEntries()) {
              shift += (entry as PerformanceEntry & {value: number}).value;
            }
          }).observe({type: 'layout-shift', buffered: true});
          const ready = Math.max(
            ...performance
              .getEntriesByType('resource')
              .map(entry => (entry as PerformanceResourceTiming).responseEnd),
            performance.getEntriesByType('navigation')[0].duration,
          );
          // The observers report what they buffered on the next turn.
          setTimeout(() => resolve({ready, paint, shift}), 100);
        }),
    );

    const total = (key: 'sent' | 'whole') =>
      (sizes.reduce((sum, size) => sum + size[key], 0) / 1000).toFixed(1);
    console.log(
      `weight of ${path}: ${sizes.length} requests, ${total('sent')} kB sent compressed, ${total('whole')} kB whole; ready in ${Math.round(timing.ready)} ms, largest paint at ${Math.round(timing.paint)} ms, layout shift ${timing.shift.toFixed(3)}`,
    );

    // Everything the page needs has arrived, and its largest part is drawn.
    expect(timing.ready).toBeLessThan(3000);
    expect(timing.paint).toBeGreaterThan(0);
    expect(timing.paint).toBeLessThan(2500);
    expect(timing.shift).toBeLessThan(0.1);
  });
}
