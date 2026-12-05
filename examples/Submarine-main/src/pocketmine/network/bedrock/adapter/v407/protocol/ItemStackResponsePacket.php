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

namespace pocketmine\network\bedrock\adapter\v407\protocol;

#include <rules/DataPacket.h>


use function count;

class ItemStackResponsePacket extends \pocketmine\network\bedrock\adapter\v419\protocol\ItemStackResponsePacket{
	use PacketTrait;

	public function decodePayload(){
		$this->result = $this->getBool() ? self::RESULT_OK : self::RESULT_ERROR;
		$this->requestId = $this->getVarInt();

		for($i = 0, $count = $this->getUnsignedVarInt(); $i < $count; ++$i){
			$this->containerInfo[] = $this->getStackResponseContainerInfo();
		}
	}

	public function encodePayload(){
		$this->putBool($this->result === self::RESULT_OK);
		$this->putVarInt($this->requestId);

		$this->putUnsignedVarInt(count($this->containerInfo));
		foreach($this->containerInfo as $info){
			$this->putStackResponseContainerInfo($info);
		}
	}
}