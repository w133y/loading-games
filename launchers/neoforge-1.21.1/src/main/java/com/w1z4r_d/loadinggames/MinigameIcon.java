package com.w1z4r_d.loadinggames;

import com.w1z4r_d.loadinggames.games.LoadingGames;
import net.minecraft.client.Minecraft;
import net.minecraft.client.gui.GuiGraphics;
import net.minecraft.client.gui.components.Button;
import net.minecraft.client.gui.components.Tooltip;
import net.minecraft.network.chat.Component;
import net.minecraft.util.FastColor;

/** Small icon in the corner of the title screen, in the colors of the loading window. */
final class MinigameIcon extends Button {
    private static final int SIZE = 16;

    /** The copyright line and the line that NeoForge may put above it stay visible. */
    MinigameIcon(int screenWidth, int screenHeight) {
        super(screenWidth - SIZE - 4, screenHeight - SIZE - 24, SIZE, SIZE,
                Component.literal(LoadingGames.iconName()), button -> LoadingGamesMod.openOrClose(), DEFAULT_NARRATION);
        setTooltip(Tooltip.create(getMessage()));
    }

    @Override
    protected void renderWidget(GuiGraphics graphics, int mouseX, int mouseY, float partialTick) {
        var background = LoadingGames.background(Minecraft.getInstance().options.darkMojangStudiosBackground().get());
        var foreground = LoadingGames.foreground();
        var active = isHoveredOrFocused();
        var plate = active ? foreground : background;
        var ink = active ? background : foreground;
        rectangle(graphics, 0, 0, SIZE, SIZE, plate);
        rectangle(graphics, 3, 3, 2, 6, ink);
        rectangle(graphics, 11, 7, 2, 6, ink);
        rectangle(graphics, 7, 7, 2, 2, ink);
    }

    private void rectangle(GuiGraphics graphics, int x, int y, int width, int height, int color) {
        var left = getX() + x;
        var top = getY() + y;
        graphics.fill(left, top, left + width, top + height, FastColor.ARGB32.color(Math.round(alpha * 255), color));
    }
}
