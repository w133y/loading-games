package com.w1z4r_d.loadinggames;

import com.w1z4r_d.loadinggames.games.LoadingGames;
import net.minecraft.client.Minecraft;
import net.minecraft.client.gui.GuiGraphics;
import net.minecraft.client.gui.components.AbstractWidget;
import net.minecraft.client.gui.components.Tooltip;
import net.minecraft.client.gui.narration.NarrationElementOutput;
import net.minecraft.client.input.KeyEvent;
import net.minecraft.client.input.MouseButtonEvent;
import net.minecraft.network.chat.Component;

/**
 * Small icon in the corner of the title screen. For 1.21.9 to 1.21.11. It is not a Button, because
 * 1.21.11 has changed how those are drawn.
 */
public final class MinigameIcon extends AbstractWidget {
    MinigameIcon(int screenWidth, int screenHeight) {
        super(IconPicture.left(screenWidth), IconPicture.top(screenHeight), IconPicture.SIZE, IconPicture.SIZE,
                Component.literal(LoadingGames.iconName()));
        setTooltip(Tooltip.create(getMessage()));
    }

    @Override
    protected void renderWidget(GuiGraphics graphics, int mouseX, int mouseY, float partialTick) {
        IconPicture.draw(graphics::fill, getX(), getY(), isHoveredOrFocused(), alpha,
                Minecraft.getInstance().options.darkMojangStudiosBackground().get());
    }

    @Override
    public void onClick(MouseButtonEvent event, boolean doubleClick) {
        LoadingGamesClient.openOrClose();
    }

    @Override
    public boolean keyPressed(KeyEvent event) {
        if (!isActive() || !event.isSelection()) {
            return false;
        }
        playDownSound(Minecraft.getInstance().getSoundManager());
        LoadingGamesClient.openOrClose();
        return true;
    }

    @Override
    protected void updateWidgetNarration(NarrationElementOutput output) {
        defaultButtonNarrationText(output);
    }
}
