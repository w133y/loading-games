package com.w1z4r_d.loadinggames;

import com.w1z4r_d.loadinggames.games.LoadingGames;
import net.minecraft.client.Minecraft;
import net.minecraft.client.gui.GuiGraphicsExtractor;
import net.minecraft.client.gui.components.AbstractWidget;
import net.minecraft.client.gui.components.Tooltip;
import net.minecraft.client.gui.narration.NarrationElementOutput;
import net.minecraft.client.input.KeyEvent;
import net.minecraft.client.input.MouseButtonEvent;
import net.minecraft.network.chat.Component;

/**
 * Small icon in the corner of the title screen. For 26.1 and newer. It is not a Button, because those
 * can not be drawn in the same way in all of these versions.
 */
public final class MinigameIcon extends AbstractWidget {
    MinigameIcon(int screenWidth, int screenHeight) {
        super(IconPicture.left(screenWidth), IconPicture.top(screenHeight), IconPicture.SIZE, IconPicture.SIZE,
                Component.literal(LoadingGames.iconName()));
        setTooltip(Tooltip.create(getMessage()));
    }

    // Every version has one of these two, so neither is marked as an override.
    protected void extractWidgetRenderState(GuiGraphicsExtractor graphics) {
        IconPicture.draw(graphics::fill, getX(), getY(), isHovered() || isFocused(), alpha,
                Minecraft.getInstance().options.darkMojangStudiosBackground().get());
    }

    /** Before 26.4. */
    protected void extractWidgetRenderState(GuiGraphicsExtractor graphics, int mouseX, int mouseY, float partialTick) {
        extractWidgetRenderState(graphics);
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
