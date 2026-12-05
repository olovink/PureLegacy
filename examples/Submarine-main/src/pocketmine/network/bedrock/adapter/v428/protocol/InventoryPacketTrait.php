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

namespace pocketmine\network\bedrock\adapter\v428\protocol;

use pocketmine\network\bedrock\protocol\types\inventory\ItemInstance;

trait InventoryPacketTrait{
	use PacketTrait;

	public function getItemInstance() : ItemInstance{
		$inst = new ItemInstance();
		$inst->stackNetworkId = $this->getVarInt();
		$inst->stack = $this->getItemStackWithoutStackId();
		return $inst;
	}

	public function putItemInstance($instance) : void{
		assert($instance instanceof ItemInstance);

		$this->putVarInt($instance->stackNetworkId);
		$this->putItemStackWithoutStackId($instance->stack);
	}
}