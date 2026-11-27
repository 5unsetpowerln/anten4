import { expect, test, type Page } from '@playwright/test';

async function expectNoHorizontalScroll(page: Page) {
	const { scrollWidth, clientWidth } = await page.evaluate(() => ({
		scrollWidth: document.documentElement.scrollWidth,
		clientWidth: document.documentElement.clientWidth
	}));
	expect(scrollWidth).toBeLessThanOrEqual(clientWidth);
}

test('fits a 360 px wide screen', async ({ page }) => {
	await page.goto('/');
	await expect(page.getByRole('link', { name: 'Narrow screens' })).toBeVisible();
	await expectNoHorizontalScroll(page);

	// The article has a long unbroken word and a wide code block.
	await page.getByRole('link', { name: 'Narrow screens' }).click();
	await expect(page.getByRole('tabpanel').getByText('Engineers studied the problem for weeks').first()).toBeVisible();
	await expectNoHorizontalScroll(page);

	await page.getByRole('tab', { name: 'Japanese' }).click();
	await expect(page.getByRole('tabpanel')).toContainText('fake translation (polished)');
	await expectNoHorizontalScroll(page);

	await page.getByRole('button', { name: 'Chat' }).click();
	const dialog = page.getByRole('dialog');
	await expect(dialog.getByRole('textbox', { name: 'Message' })).toBeVisible();
	const box = await dialog.boundingBox();
	expect(box!.x).toBeGreaterThanOrEqual(0);
	expect(box!.x + box!.width).toBeLessThanOrEqual(360);
	await expectNoHorizontalScroll(page);

	// The usage tables scroll inside their own box.
	await page.goto('/usage');
	await expect(page.getByRole('heading', { level: 1, name: 'Usage' })).toBeVisible();
	await expect(page.getByRole('table', { name: 'By use' })).toBeVisible();
	await expectNoHorizontalScroll(page);
});
