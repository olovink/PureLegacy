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

namespace pocketmine\network\bedrock\adapter;

use pocketmine\network\bedrock\protocol\DataPacket;

interface ProtocolAdapter{

	/**
	 * @param string $buf
	 *
	 * @return DataPacket|null
	 */
	public function processClientToServer(string $buf) : ?DataPacket;

	/**
	 * @param DataPacket $packet
	 *
	 * @return DataPacket|null
	 */
	public function processServerToClient(DataPacket $packet) : ?DataPacket;

	/**
	 * @param int $runtimeId
	 *
	 * @return int
	 */
	public function translateBlockId(int $runtimeId) : int;

	/**
	 * @return int
	 */
	public function getChunkProtocol() : int;

	/**
	 * @return int
	 */
	public function getProtocolVersion() : int;

	/**
	 * @return int
	 */
	public function getRakNetProtocolVersion() : int;
}