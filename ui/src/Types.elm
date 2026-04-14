module Types exposing
    ( ApiError(..)
    , CurveKind(..)
    , Hop
    , Page(..)
    , Pool
    , Quote
    , QuoteForm
    , QuoteStatus(..)
    , RemoteData(..)
    , Route
    , RouteKind(..)
    , ServerMsg(..)
    , SplitLeg
    , SwapOutput
    , Token
    , apiErrorToString
    , emptyQuoteForm
    , pageLabel
    , statusClass
    , statusLabel
    )


type Page
    = TokensPage
    | PoolsPage
    | QuotePage


pageLabel : Page -> String
pageLabel page =
    case page of
        TokensPage ->
            "Tokens"

        PoolsPage ->
            "Pools"

        QuotePage ->
            "Quote"


type RemoteData a
    = NotAsked
    | Loading
    | Failure ApiError
    | Success a


type ApiError
    = NetworkDown
    | Timeout
    | BadStatus Int String
    | BadBody String
    | BadUrl String


apiErrorToString : ApiError -> String
apiErrorToString err =
    case err of
        NetworkDown ->
            "network unreachable -- is swaproute-api running on 127.0.0.1:3000?"

        Timeout ->
            "request timed out"

        BadStatus code message ->
            "HTTP " ++ String.fromInt code ++ ": " ++ message

        BadBody detail ->
            "response parse error: " ++ detail

        BadUrl url ->
            "bad url: " ++ url


type alias Token =
    { id : String
    , label : String
    }


type CurveKind
    = ConstantProduct { feeBps : Int }
    | StableSwap { amplification : Int, feeBps : Int }


type alias Pool =
    { id : Int
    , tokenA : String
    , tokenB : String
    , reserveA : String
    , reserveB : String
    , curve : CurveKind
    }


type alias Hop =
    { poolId : Int
    , tokenIn : String
    , tokenOut : String
    }


type alias Route =
    { hops : List Hop
    }


type alias SplitLeg =
    { weightBps : Int
    , route : Route
    }


type RouteKind
    = SingleRoute Route
    | SplitRoute (List SplitLeg)


type QuoteStatus
    = Fresh
    | Stale Int
    | Expired


statusLabel : QuoteStatus -> String
statusLabel status =
    case status of
        Fresh ->
            "fresh"

        Stale secs ->
            "stale (valid through " ++ String.fromInt secs ++ ")"

        Expired ->
            "expired"


statusClass : QuoteStatus -> String
statusClass status =
    case status of
        Fresh ->
            "status-fresh"

        Stale _ ->
            "status-stale"

        Expired ->
            "status-stale"


type alias SwapOutput =
    { amountOut : String
    , priceImpactBps : Int
    }


type alias Quote =
    { tokenIn : String
    , tokenOut : String
    , swap : SwapOutput
    , route : RouteKind
    , gasEstimate : Int
    , status : QuoteStatus
    }


type ServerMsg
    = FrameMsg Int Quote
    | ErrorMsg String
    | DoneMsg


type alias QuoteForm =
    { tokenIn : String
    , tokenOut : String
    , amountIn : String
    , maxHops : String
    }


emptyQuoteForm : QuoteForm
emptyQuoteForm =
    { tokenIn = ""
    , tokenOut = ""
    , amountIn = ""
    , maxHops = "4"
    }
