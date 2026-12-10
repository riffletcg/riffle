import {
  expect,
  expectFits,
  expectNoViolation,
  missing,
  pages,
  test,
} from './site.ts';

for (const path of [...pages, missing]) {
  test(`${path} has no accessibility violation an automated scan can find`, async ({
    page,
  }) => {
    await page.goto(path);
    const scan = await expectNoViolation(page);
    console.log(
      `axe on ${path}: ${scan.violations.length} violations, ${scan.passes.length} rules passed, ${scan.incomplete.length} for a person to check`,
    );
  });
}

// The accessibility statement says nothing moves for a reader who asks for reduced motion.
for (const path of pages) {
  test(`${path} runs no animation or transition for a reader who asks for reduced motion`, async ({
    page,
  }) => {
    await page.emulateMedia({reducedMotion: 'reduce'});
    await page.goto(path);
    const running = await page.evaluate(() =>
      document
        .getAnimations()
        .filter(animation => animation.playState === 'running')
        .map(animation => animation.constructor.name),
    );
    expect(running).toEqual([]);
  });
}

test('the keyboard reaches a skip link first, and it leads to the content', async ({
  page,
}) => {
  await page.goto('/promises');
  await page.keyboard.press('Tab');
  const skip = page.getByRole('link', {name: 'Skip to the content'});
  await expect(skip).toBeFocused();
  await expect(skip).toBeInViewport();
  await page.keyboard.press('Enter');
  await expect(page.getByRole('main')).toBeFocused();
});

test('the keyboard reaches every link, and each shows a focus ring', async ({
  page,
}) => {
  await page.goto('/');
  const links = await page.getByRole('link').count();
  for (let reached = 0; reached < links; reached++) {
    await page.keyboard.press('Tab');
    const ring = await page.evaluate(() => {
      const focused = document.activeElement!;
      const {outlineStyle, outlineWidth} = getComputedStyle(focused);
      return {
        link: focused.tagName,
        visible: outlineStyle !== 'none' && parseFloat(outlineWidth) >= 2,
      };
    });
    expect(ring).toEqual({link: 'A', visible: true});
  }
});

test('nothing moves for a reader who asks for reduced motion', async ({
  page,
}) => {
  await page.emulateMedia({reducedMotion: 'reduce'});
  await page.goto('/');
  await page.getByRole('link', {name: 'Promises', exact: true}).click();
  await expect(page).toHaveURL('/promises');
  const moving = await page.evaluate(() => ({
    animations: document.getAnimations().length,
    smoothScroll: getComputedStyle(document.documentElement).scrollBehavior,
  }));
  expect(moving).toEqual({animations: 0, smoothScroll: 'auto'});
});

test('every page fits a narrow screen without scrolling sideways', async ({
  page,
}) => {
  await page.setViewportSize({width: 320, height: 640});
  for (const path of pages) {
    await page.goto(path);
    await expectFits(page, path);
  }
});

test('the site is drawn light, whatever the reader’s device prefers', async ({
  page,
}) => {
  await page.emulateMedia({colorScheme: 'dark'});
  await page.goto('/');
  const background = await page.evaluate(
    () => getComputedStyle(document.body).backgroundColor,
  );
  expect(background).toBe('rgb(247, 245, 249)');
});
