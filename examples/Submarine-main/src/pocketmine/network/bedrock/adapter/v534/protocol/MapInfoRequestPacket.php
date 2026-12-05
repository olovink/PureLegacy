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

#include <rules/DataPacket.h>


namespace pocketmine\network\bedrock\adapter\v534\protocol;

class MapInfoRequestPacket extends \pocketmine\network\bedrock\protocol\MapInfoRequestPacket{

	public function decodePayload(){
		$this->mapId = $this->getActorUniqueId();
	}

	public function encodePayload(){
		$this->putActorUniqueId($this->mapId);
	}
}