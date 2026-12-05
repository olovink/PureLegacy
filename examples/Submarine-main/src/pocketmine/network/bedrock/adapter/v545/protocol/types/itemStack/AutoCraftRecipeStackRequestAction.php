<?php

/*
 *
 *                            __  __ _
 *     /\                    |  \/  (_)
 *    /  \   __ _ _   _  __ _| \  / |_ _ __   ___
 *   / /\ \ / _` | | | |/ _` | |\/| | | '_ \ / _ \
 *  / ____ \ (_| | |_| | (_| | |  | | | | | |  __/
 * /_/    \_\__, |\__,_|\__,_|_|  |_|_|_| |_|\___|
 *             | |
 *             |_|
 *
 * This program is private software. No license required.
 * Publication of this program is forbidden and will be punished.
 *
 * @author GreenWix Project
 * @link https://www.greenwix.fun
 *
 *
*/

declare(strict_types=1);

namespace pocketmine\network\bedrock\adapter\v545\protocol\types\itemStack;

use pocketmine\network\bedrock\protocol\DataPacket;

class AutoCraftRecipeStackRequestAction extends \pocketmine\network\bedrock\protocol\types\itemStack\AutoCraftRecipeStackRequestAction{

	public function decode(DataPacket $stream) : void{
		$this->recipeNetworkId = $stream->getUnsignedVarInt();
		$this->repetitions = $stream->getByte();
	}

	public function encode(DataPacket $stream) : void{
		$stream->putUnsignedVarInt($this->recipeNetworkId);
		$stream->putByte($this->repetitions);
	}
}