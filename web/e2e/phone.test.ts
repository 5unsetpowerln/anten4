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

	// The chat stays below the article, inside the screen.
	const reading = page.locator('.reading');
	const chat = page.getByRole('region', { name: 'Chat' });
	await expect(chat.getByRole('textbox', { name: 'Message' })).toBeInViewport();
	const readingBox = (await reading.boundingBox())!;
	const chatBox = (await chat.boundingBox())!;
	expect(chatBox.y).toBeGreaterThanOrEqual(readingBox.y + readingBox.height);
	expect(chatBox.x).toBeGreaterThanOrEqual(0);
	expect(chatBox.x + chatBox.width).toBeLessThanOrEqual(360);
	expect(chatBox.y + chatBox.height).toBeLessThanOrEqual(740);
	// The article scrolls in its pane, which must not scroll sideways either.
	expect(await reading.evaluate((el) => el.scrollWidth <= el.clientWidth)).toBe(true);
	await expectNoHorizontalScroll(page);

	// Dragging the bar between them 100 px up makes the chat 100 px taller.
	const separator = page.getByRole('separator', { name: 'Resize chat' });
	const handle = (await separator.boundingBox())!;
	const x = handle.x + handle.width / 2;
	await page.mouse.move(x, handle.y + handle.height / 2);
	await page.mouse.down();
	await page.mouse.move(x, handle.y + handle.height / 2 - 100, { steps: 5 });
	await page.mouse.up();
	expect(Math.abs((await chat.boundingBox())!.height - chatBox.height - 100)).toBeLessThan(2);

	// The usage tables scroll inside their own box.
	await page.goto('/usage');
	await expect(page.getByRole('heading', { level: 1, name: 'Usage' })).toBeVisible();
	await expect(page.getByRole('table', { name: 'By use' })).toBeVisible();
	await expectNoHorizontalScroll(page);
});
