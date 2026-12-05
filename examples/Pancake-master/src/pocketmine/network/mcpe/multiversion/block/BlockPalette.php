<?php

/*
 *
 *  ____            _        _   __  __ _                  __  __ ____
 * |  _ \ ___   ___| | _____| |_|  \/  (_)_ __   ___      |  \/  |  _ \
 * | |_) / _ \ / __| |/ / _ \ __| |\/| | | '_ \ / _ \_____| |\/| | |_) |
 * |  __/ (_) | (__|   <  __/ |_| |  | | | | | |  __/_____| |  | |  __/
 * |_|   \___/ \___|_|\_\___|\__|_|  |_|_|_| |_|\___|     |_|  |_|_|
 *
 * This program is free software: you can redistribute it and/or modify
 * it under the terms of the GNU Lesser General Public License as published by
 * the Free Software Foundation, either version 3 of the License, or
 * (at your option) any later version.
 *
 * @author PocketMine Team
 * @link http://www.pocketmine.net/
 *
 *
*/

declare(strict_types=1);

namespace pocketmine\network\mcpe\multiversion\block;

use pocketmine\network\mcpe\multiversion\block\palettes\Palette;
use pocketmine\network\mcpe\multiversion\block\palettes\BlockPalette220;
use pocketmine\network\mcpe\multiversion\block\palettes\BlockPalette221;
use pocketmine\network\mcpe\multiversion\block\palettes\BlockPalette240;
use pocketmine\network\mcpe\multiversion\block\palettes\BlockPalette260;
use pocketmine\network\mcpe\multiversion\block\palettes\BlockPalette270;
use pocketmine\network\mcpe\multiversion\block\palettes\BlockPalette274;
use pocketmine\network\mcpe\multiversion\block\palettes\BlockPalette280;
use pocketmine\network\mcpe\multiversion\block\palettes\BlockPalette310;
use pocketmine\network\mcpe\multiversion\block\palettes\BlockPalette330;
use pocketmine\network\mcpe\multiversion\block\palettes\BlockPalette340;
use pocketmine\network\mcpe\multiversion\block\palettes\BlockPalette354;
use pocketmine\network\mcpe\multiversion\block\palettes\BlockPalette360;
use pocketmine\network\mcpe\multiversion\block\palettes\BlockPalette370;
use pocketmine\network\mcpe\multiversion\block\palettes\BlockPalette389;
use pocketmine\network\mcpe\multiversion\block\palettes\BlockPalette407;
use pocketmine\network\mcpe\multiversion\block\palettes\BlockPalette408;
use pocketmine\network\mcpe\multiversion\block\palettes\BlockPalette419;
use pocketmine\network\mcpe\multiversion\block\palettes\BlockPalette428;
use pocketmine\network\mcpe\multiversion\block\palettes\BlockPalette440;
use pocketmine\network\mcpe\multiversion\block\palettes\BlockPalette448;
use pocketmine\network\mcpe\multiversion\block\palettes\BlockPalette465;
use pocketmine\network\mcpe\multiversion\block\palettes\BlockPalette471;
use pocketmine\network\mcpe\multiversion\block\palettes\BlockPalette486;
use pocketmine\network\mcpe\multiversion\block\palettes\BlockPalette503;
use pocketmine\network\mcpe\multiversion\block\palettes\BlockPalette526;
use pocketmine\network\mcpe\multiversion\block\palettes\BlockPalette534;
use pocketmine\network\mcpe\multiversion\block\palettes\BlockPalette544;
use pocketmine\network\mcpe\multiversion\block\palettes\BlockPalette560;
use pocketmine\network\mcpe\multiversion\block\palettes\BlockPalette567;
use pocketmine\network\mcpe\multiversion\block\palettes\BlockPalette575;
use pocketmine\network\mcpe\multiversion\block\palettes\BlockPalette582;
use pocketmine\network\mcpe\multiversion\block\palettes\BlockPalette589;
use pocketmine\network\mcpe\multiversion\block\palettes\BlockPalette594;
use pocketmine\network\mcpe\multiversion\block\palettes\BlockPalette618;
use pocketmine\network\mcpe\multiversion\block\palettes\BlockPalette622;
use pocketmine\network\mcpe\multiversion\block\palettes\BlockPalette630;
use pocketmine\network\mcpe\multiversion\block\palettes\BlockPalette649;
use pocketmine\network\mcpe\multiversion\block\palettes\BlockPalette662;
use pocketmine\network\mcpe\multiversion\block\palettes\BlockPalette671;
use pocketmine\network\mcpe\multiversion\block\palettes\BlockPalette685;
use pocketmine\scheduler\async\AsyncTaskPromise;
use pocketmine\network\mcpe\protocol\ProtocolInfo;
use pocketmine\Server;
use function krsort;

class BlockPalette{
	/** @var Palette[] */
    protected static $palettes = [];

    /**
     * @param int $paletteProtocol
     */
    public static function initPalette(int $paletteProtocol) : void{
    }

    /**
     * @param int $playerProtocol
     * 
     * @return ?Palette
     */
    public static function getPalette(int $playerProtocol) : ?Palette{
        foreach(self::$palettes as $protocol => $paletteClass){
            if($playerProtocol >= $protocol){
                return clone $paletteClass;
            }
        }
        return null;
    }

    /**
     * @param Palette $palette
     * @param int $paletteProtocol
     * 
     * @return void
     */
    public static function addPalette(Palette $palette, int $paletteProtocol) : void{
        // TODO: как по мне, подойдет для каких-нибудь плагинов. Но вообще, это сделано для CraftingDataBuildTask
        self::$palettes[$paletteProtocol] = $palette;
        krsort(self::$palettes);
    }

}
