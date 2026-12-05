<?php

declare(strict_types=1);

namespace pocketmine\network\mcpe\encryption;

use Closure;
use InvalidArgumentException;
use JsonException;
use pocketmine\network\mcpe\JwtUtils;
use pocketmine\scheduler\async\AsyncTask;
use pocketmine\Server;
use RuntimeException;
use function igbinary_serialize;
use function igbinary_unserialize;
use function openssl_error_string;
use function openssl_free_key;
use function openssl_pkey_get_details;
use function openssl_pkey_new;
use function random_bytes;

class PrepareEncryptionTask extends AsyncTask{

	private const string PREPARE_ENCRYPTION_RESOLVEFN_KEY = "prepareEncryption.resolveFn";

	private static $SERVER_PRIVATE_KEY = null;

	/** @var string */
	private $serverPrivateKey;
	/** @var string */
	private $serverPublickey;

	/** @var string|null */
	private $aesKey = null;
	/** @var string|null */
	private $handshakeJwt = null;
	/** @var string */
	private $clientPub;
	private $serverTokenRandom;

	/**
	 * @phpstan-param Closure(string $encryptionKey, string $handshakeJwt) : void $onCompletion
	 */
	public function __construct(string $clientPub, Closure $onCompletion){
		if(self::$SERVER_PRIVATE_KEY === null){
			$serverPrivateKey = openssl_pkey_new(["ec" => ["curve_name" => "secp384r1"]]);

			if($serverPrivateKey === false){
				throw new RuntimeException("openssl_pkey_new() failed: " . openssl_error_string());
			}
			self::$SERVER_PRIVATE_KEY = $serverPrivateKey;
		}

		$this->serverPrivateKey = igbinary_serialize(openssl_pkey_get_details(self::$SERVER_PRIVATE_KEY));
		$this->clientPub = $clientPub;

		$this->storeLocal(self::PREPARE_ENCRYPTION_RESOLVEFN_KEY, $onCompletion);
	}

	/**
	 * @throws JsonException
	 */
	public function onRun() : void{
		/** @var mixed[] $serverPrivDetails */
		$serverPrivDetails = igbinary_unserialize($this->serverPrivateKey);
		$serverPriv = openssl_pkey_new($serverPrivDetails);

		if($serverPriv === false) throw new  InvalidArgumentException("Failed to restore server signing key from details");

		$clientPub = JwtUtils::parseDerPublicKey($this->clientPub);
		$sharedSecret = EncryptionUtils::generateSharedSecret($serverPriv, $clientPub);

		$salt = random_bytes(16);
		$this->aesKey = EncryptionUtils::generateKey($sharedSecret, $salt);

		$derServPublicKey = JwtUtils::emitDerPublicKey($serverPriv);

		$this->serverPublickey = base64_encode($derServPublicKey);
		$this->handshakeJwt = EncryptionUtils::generateServerHandshakeJwt($derServPublicKey, $serverPriv, $salt);

		$this->serverTokenRandom = $salt;

		@openssl_free_key($serverPriv);
		@openssl_free_key($clientPub);
	}

	public function onCompletion(Server $server) : void{
		/**
		 * @var Closure $callback
		 * @phpstan-var Closure(string $encryptionKey, string $handshakeJwt) : void $callback
		 */
		$callback = $this->fetchLocal(self::PREPARE_ENCRYPTION_RESOLVEFN_KEY);
		if($this->aesKey === null || $this->handshakeJwt === null){
			throw new  InvalidArgumentException("Something strange happened here ...");
		}
		$callback($this->aesKey, $this->handshakeJwt, $this->serverPublickey, $this->serverTokenRandom);
	}
}